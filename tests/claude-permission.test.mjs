import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { summary } from "../integrations/approvals.mjs";

const script = fileURLToPath(new URL("../integrations/claude/permission.mjs", import.meta.url));
const payload = {
  session_id: "abc-123",
  cwd: "/work/docket",
  hook_event_name: "PermissionRequest",
  tool_name: "Bash",
  tool_input: { command: "API_TOKEN=s3cr3t npm publish", description: "Publish" },
};

function setup({ alive = true } = {}) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "docket-approval-"));
  const directory = path.join(root, "dev.mustafarikan.docket", "approvals");
  fs.mkdirSync(directory, { recursive: true, mode: 0o700 });
  if (alive) fs.writeFileSync(path.join(directory, "docket.alive"), "1");
  return { root, directory };
}

// Runs the hook; `answer(request, directory)` plays Docket once the request file appears.
function run(root, { input = JSON.stringify(payload), timeout = "5", answer } = {}) {
  const directory = path.join(root, "dev.mustafarikan.docket", "approvals");
  const started = Date.now();
  const child = spawn(process.execPath, [script], {
    env: { ...process.env, XDG_CONFIG_HOME: root, DOCKET_APPROVAL_TIMEOUT: timeout },
  });
  let stdout = "";
  child.stdout.on("data", chunk => { stdout += chunk; });
  child.stdin.end(input);
  let seen;
  const poll = setInterval(() => {
    const file = fs.readdirSync(directory).find(name => /^[0-9a-f-]{36}\.json$/.test(name));
    if (!file || seen) return;
    seen = { name: file, mode: fs.statSync(path.join(directory, file)).mode & 0o777,
      request: JSON.parse(fs.readFileSync(path.join(directory, file), "utf8")) };
    answer?.(seen.request, directory);
  }, 20);
  return new Promise(resolve => child.on("close", status => {
    clearInterval(poll);
    resolve({ status, stdout, seen, elapsed: Date.now() - started, left: fs.readdirSync(directory) });
  }));
}

const decide = behavior => (request, directory) =>
  fs.writeFileSync(path.join(directory, `${request.id}.decision.json`), typeof behavior === "string" ? JSON.stringify({ behavior }) : behavior);

test("Docket not running: exits at once with no output and writes nothing", async () => {
  const { root, directory } = setup({ alive: false });
  try {
    const result = await run(root, { timeout: "30" });
    assert.equal(result.status, 0);
    assert.equal(result.stdout, "");
    assert.ok(result.elapsed < 3000, `took ${result.elapsed} ms`);
    assert.deepEqual(result.left, []);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("a stale heartbeat counts as Docket not running", async () => {
  const { root, directory } = setup();
  try {
    const old = new Date(Date.now() - 60_000);
    fs.utimesSync(path.join(directory, "docket.alive"), old, old);
    const result = await run(root, { timeout: "30" });
    assert.equal(result.stdout, "");
    assert.ok(result.elapsed < 3000);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("allow: request file is private and redacted, output allows, files cleaned up", async () => {
  const { root } = setup();
  try {
    const result = await run(root, { answer: decide("allow") });
    assert.equal(result.status, 0);
    assert.deepEqual(JSON.parse(result.stdout), {
      hookSpecificOutput: { hookEventName: "PermissionRequest", decision: { behavior: "allow" } },
    });
    assert.equal(result.seen.mode, 0o600);
    const { request } = result.seen;
    assert.deepEqual(Object.keys(request).sort(),
      ["created_at", "cwd", "hook_pid", "id", "provider", "session_id", "summary", "tool_name"]);
    assert.equal(request.provider, "claude");
    assert.equal(request.session_id, "abc-123");
    assert.equal(request.tool_name, "Bash");
    assert.equal(request.summary, "API_TOKEN=*** npm publish");
    assert.deepEqual(result.left, ["docket.alive"]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("deny: output denies with a message", async () => {
  const { root } = setup();
  try {
    const result = await run(root, { answer: decide("deny") });
    const decision = JSON.parse(result.stdout).hookSpecificOutput.decision;
    assert.equal(decision.behavior, "deny");
    assert.equal(typeof decision.message, "string");
    assert.deepEqual(result.left, ["docket.alive"]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("timeout: no output, files cleaned up", async () => {
  const { root } = setup();
  try {
    const keepAlive = setInterval(() => fs.writeFileSync(path.join(root, "dev.mustafarikan.docket", "approvals", "docket.alive"), "1"), 200);
    const result = await run(root, { timeout: "1" });
    clearInterval(keepAlive);
    assert.equal(result.stdout, "");
    assert.ok(result.seen, "request was written while waiting");
    assert.ok(result.elapsed >= 900);
    assert.deepEqual(result.left, ["docket.alive"]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("malformed or unknown decisions never allow", async () => {
  for (const bad of ["{not json", JSON.stringify({ behavior: "ALLOW" }), JSON.stringify({ decision: "allow" })]) {
    const { root } = setup();
    try {
      const result = await run(root, { answer: decide(bad) });
      assert.equal(result.stdout, "", bad);
      assert.deepEqual(result.left, ["docket.alive"]);
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  }
});

test("broken input, other events and native-only tools produce no decision", async () => {
  const { root } = setup();
  try {
    for (const input of ["{nope", JSON.stringify({ ...payload, hook_event_name: "PreToolUse" }),
      JSON.stringify({ ...payload, tool_name: "AskUserQuestion" })]) {
      const result = await run(root, { input, answer: decide("allow") });
      assert.equal(result.stdout, "", input);
      assert.equal(result.seen, undefined);
    }
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("summary is one short line without obvious secrets", () => {
  assert.equal(summary("curl -H 'Authorization: Bearer abc.def' x"), "curl -H 'Authorization: Bearer *** x");
  assert.equal(summary("mysql --password hunter2\nrm -rf /"), "mysql --password *** rm -rf /");
  assert.equal(summary("x".repeat(500)).length, 200);
  assert.equal(summary(42), null);
});
