import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { configRoot, envFor, removeConfigRoot } from "./config-root.mjs";
import * as cursor from "../integrations/cursor/approval.mjs";
import * as antigravity from "../integrations/antigravity/approval.mjs";
import * as grok from "../integrations/grok/approval.mjs";

const tools = {
  cursor: {
    module: cursor,
    payload: { hook_event_name: "beforeShellExecution", command: "rm -rf build", cwd: "/w", conversation_id: "c-1", workspace_roots: ["/w"] },
    safe: null, // Cursor hooks only shell and MCP: nothing is "not risky".
    allow: { permission: "allow" },
    fallback: { permission: "ask" },
  },
  antigravity: {
    module: antigravity,
    payload: { hookEventName: "PreToolUse", conversationId: "a-1", cwd: "/w", toolCall: { id: "t1", name: "run_command", args: { CommandLine: "rm -rf build" } } },
    safe: { hookEventName: "PreToolUse", conversationId: "a-1", cwd: "/w", toolCall: { id: "t2", name: "read_file", args: { AbsolutePath: "/w/a" } } },
    allow: { decision: "allow" },
    fallback: { decision: "ask" },
  },
  grok: {
    module: grok,
    payload: { hookEventName: "pre_tool_use", sessionId: "g-1", cwd: "/w", permissionMode: "default", toolName: "run_terminal_command", toolInput: { command: "rm -rf build" } },
    safe: { hookEventName: "pre_tool_use", sessionId: "g-1", cwd: "/w", permissionMode: "default", toolName: "read_file", toolInput: { path: "/w/a" } },
    allow: { decision: "defer" }, // Grok's "Continue": its own prompt decides.
    fallback: { decision: "defer" },
  },
};

function setup(alive = { at: 1, scope: "all" }) {
  const { root } = configRoot("docket-hooks-");
  const directory = path.join(root, "dev.mustafarikan.docket", "approvals");
  fs.mkdirSync(directory, { recursive: true, mode: 0o700 });
  if (alive) fs.writeFileSync(path.join(directory, "docket.alive"), JSON.stringify(alive));
  return { root, directory, cleanup: () => removeConfigRoot(root) };
}

// Plays Docket: answers the first request with `behavior` and records it.
function answer(directory, behavior) {
  const seen = [];
  const timer = setInterval(() => {
    for (const name of fs.readdirSync(directory)) {
      if (!/^[0-9a-f-]{36}\.json$/.test(name) || seen.some(r => `${r.id}.json` === name)) continue;
      const request = JSON.parse(fs.readFileSync(path.join(directory, name), "utf8"));
      seen.push(request);
      if (behavior) fs.writeFileSync(path.join(directory, `${request.id}.decision.json`), JSON.stringify({ behavior }));
    }
  }, 10);
  return { seen, stop: () => clearInterval(timer) };
}

for (const [provider, tool] of Object.entries(tools)) {
  test(`${provider}: allow, deny, timeout and Docket-down map to the tool's own answers`, async () => {
    const { root, directory, cleanup } = setup();
    const options = { root, pollMs: 10, waitMs: 400 };
    try {
      let docket = answer(directory, "allow");
      assert.deepEqual(await tool.module.decide(tool.payload, options), tool.allow);
      docket.stop();
      assert.equal(docket.seen[0].provider, provider);
      assert.equal(docket.seen[0].summary, "rm -rf build");
      assert.match(docket.seen[0].session_id, /^[acg]-1$/);

      docket = answer(directory, "deny");
      const denied = await tool.module.decide(tool.payload, options);
      docket.stop();
      assert.equal(denied.permission ?? denied.decision, "deny");

      docket = answer(directory, null);
      const started = Date.now();
      assert.deepEqual(await tool.module.decide(tool.payload, options), tool.fallback, "timeout");
      docket.stop();
      assert.ok(Date.now() - started >= 350 && docket.seen.length === 1);
      assert.deepEqual(fs.readdirSync(directory), ["docket.alive"], "no request left behind");

      fs.rmSync(path.join(directory, "docket.alive"));
      docket = answer(directory, "allow");
      assert.deepEqual(await tool.module.decide(tool.payload, options), tool.fallback, "Docket closed");
      docket.stop();
      assert.equal(docket.seen.length, 0);
    } finally {
      cleanup();
    }
  });

  test(`${provider}: "Risky only" skips safe tools at once and still asks for risky ones`, async () => {
    const { root, directory, cleanup } = setup({ at: 1, scope: "risky" });
    const options = { root, pollMs: 10, waitMs: 400 };
    try {
      const docket = answer(directory, "deny");
      if (tool.safe) assert.deepEqual(await tool.module.decide(tool.safe, options), tool.fallback);
      assert.equal(docket.seen.length, 0, "safe call made no request");
      const risky = await tool.module.decide(tool.payload, options);
      docket.stop();
      assert.equal(risky.permission ?? risky.decision, "deny");
      assert.equal(docket.seen.length, 1);
    } finally {
      cleanup();
    }
  });

  test(`${provider}: the script prints its fallback when Docket is closed or input is broken`, () => {
    const { root, cleanup } = setup(null);
    const script = fileURLToPath(new URL(`../integrations/${provider}/approval.mjs`, import.meta.url));
    try {
      for (const input of [JSON.stringify(tool.payload), "{broken"]) {
        const result = spawnSync(process.execPath, [script], { input, env: { ...process.env, ...envFor(root), GROK_SESSION_ID: "", GROK_HOOK_EVENT: "" }, timeout: 5000 });
        assert.equal(result.status, 0);
        assert.deepEqual(JSON.parse(result.stdout), tool.fallback, input);
      }
    } finally {
      cleanup();
    }
  });
}

test("Cursor and Antigravity hooks skip Docket under Grok but still answer ask", () => {
  const { root, directory, cleanup } = setup();
  try {
    const env = { ...process.env, ...envFor(root), GROK_SESSION_ID: "g-1" };
    const shell = spawnSync(process.execPath, [fileURLToPath(new URL("../integrations/cursor/approval.mjs", import.meta.url))],
      { input: JSON.stringify(tools.cursor.payload), env, timeout: 5000 });
    assert.deepEqual(JSON.parse(shell.stdout), { permission: "ask" }, "never silence: Cursor fails open on it");
    const agy = spawnSync(process.execPath, [fileURLToPath(new URL("../integrations/antigravity/approval.mjs", import.meta.url))],
      { input: JSON.stringify(tools.antigravity.payload), env, timeout: 5000 });
    assert.deepEqual(JSON.parse(agy.stdout), { decision: "ask" });
    assert.deepEqual(fs.readdirSync(directory), ["docket.alive"]);
  } finally {
    cleanup();
  }
});

test("Grok in bypass mode and Cursor MCP calls", async () => {
  const { root, directory, cleanup } = setup();
  try {
    const docket = answer(directory, "deny");
    const options = { root, pollMs: 10, waitMs: 400 };
    assert.deepEqual(await grok.decide({ ...tools.grok.payload, permissionMode: "bypassPermissions" }, options), { decision: "defer" });
    assert.equal(docket.seen.length, 0);
    const mcp = await cursor.decide({ hook_event_name: "beforeMCPExecution", conversation_id: "c-1", tool_name: "save_issue", mcp_server_name: "linear", tool_input: { title: "x" } }, options);
    docket.stop();
    assert.equal(mcp.permission, "deny");
    assert.equal(docket.seen[0].tool_name, "MCP linear: save_issue");
    assert.equal(docket.seen[0].summary, '{"title":"x"}');
  } finally {
    cleanup();
  }
});

test("risky tool lists", () => {
  for (const name of ["run_command", "write_to_file", "write_file", "delete_file", "replace_file_content", "mcp_tool"]) assert.ok(antigravity.isRisky(name), name);
  for (const name of ["read_file", "view_file", "grep_search", "list_dir", "search_web"]) assert.ok(!antigravity.isRisky(name), name);
  for (const name of ["run_terminal_command", "search_replace", "write", "Delete", "use_tool", "linear__save_issue"]) assert.ok(grok.isRisky(name), name);
  for (const name of ["read_file", "grep", "list_dir", "glob", "web_search", "web_fetch"]) assert.ok(!grok.isRisky(name), name);
});
