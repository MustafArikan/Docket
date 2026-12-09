import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
const reporter = new URL("../integrations/antigravity/statusline.mjs", import.meta.url);

test("status reporter stores only session metadata and skips unsafe IDs", async () => {
  const config = fs.mkdtempSync(path.join(os.tmpdir(), "docket-antigravity-"));
  const reportDir = path.join(config, "dev.mustafarikan.docket", "antigravity-presence");
  const payload = {
    conversation_id: "abc-123",
    conversation_title: "Review",
    cwd: "/work/docket",
    model: { id: "gemini-model", display_name: "Gemini Model", effort: "high" },
    agent_state: "idle",
    context_window: { used_percentage: 40, total_input_tokens: 1000 },
    tool_confirmation_pending: true,
    transcript_path: "/private/transcript.jsonl",
    email: "private@example.com",
  };
  try {
    const { report } = await import(`${reporter.href}?test=${Date.now()}`);
    report(payload, reportDir, { pid: 4321, start: 99 });
    const stored = JSON.parse(fs.readFileSync(path.join(reportDir, "abc-123.json"), "utf8"));
    assert.equal(stored.project, "docket");
    assert.equal(stored.model, "Gemini Model");
    assert.equal(stored.context_percent, 40);
    assert.equal(stored.pending_confirmation, true);
    assert.equal(stored.pid, 4321);
    assert.equal(stored.pid_start, 99);
    assert.equal("email" in stored, false);
    assert.equal("transcript_path" in stored, false);
    assert.equal("total_input_tokens" in stored, false);

    report({ ...payload, conversation_id: "../escape" }, reportDir);
    assert.deepEqual(fs.readdirSync(reportDir), ["abc-123.json"]);
  } finally {
    fs.rmSync(config, { recursive: true, force: true });
  }
});

test("status reporter saves the documented gemini-weekly bucket as a weekly limit", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "docket-antigravity-limits-"));
  const file = path.join(dir, "antigravity-limits.json");
  try {
    const { reportLimits } = await import(`${reporter.href}?limits=${Date.now()}`);
    assert.equal(reportLimits({ quota: { "gemini-weekly": { remaining_amount: 3 } } }, file), false);
    assert.equal(reportLimits({ quota: { "gemini-weekly": {
      remaining_fraction: 0.75, reset_time: "2026-07-06T07:50:32Z", reset_in_seconds: 560580
    } } }, file, 1_000_000), true);
    assert.deepEqual(JSON.parse(fs.readFileSync(file, "utf8")), {
      observed_at: 1000, five_hour: null, seven_day: { used_percentage: 25, resets_at: 1783324232 }
    });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("status reporter finds the agy process above it, through a shell", async () => {
  const { agyProcess } = await import(`${reporter.href}?agy=${Date.now()}`);
  const stat = (pid, name, ppid, start) => `${pid} (${name}) S ${ppid} ${Array.from({ length: 17 }, () => 0).join(" ")} ${start} 0`;
  const procs = {
    30: stat(30, "sh", 20, 5),
    20: stat(20, "agy", 10, 777),
    10: stat(10, "tmux: server", 1, 1),
    40: stat(40, "node", 10, 1),
  };
  const read = (pid) => { if (!procs[pid]) throw new Error("gone"); return procs[pid]; };
  assert.deepEqual(agyProcess(30, read), { pid: 20, start: 777 });
  assert.deepEqual(agyProcess(20, read), { pid: 20, start: 777 });
  assert.equal(agyProcess(40, read), null, "no agy ancestor");
  assert.equal(agyProcess(99, read), null, "unreadable process");
  assert.equal(agyProcess(), null, "the test runner is not under agy");
});
