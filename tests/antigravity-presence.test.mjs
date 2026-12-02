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
    report(payload, reportDir);
    const stored = JSON.parse(fs.readFileSync(path.join(reportDir, "abc-123.json"), "utf8"));
    assert.equal(stored.project, "docket");
    assert.equal(stored.model, "Gemini Model");
    assert.equal(stored.context_percent, 40);
    assert.equal(stored.pending_confirmation, true);
    assert.equal("email" in stored, false);
    assert.equal("transcript_path" in stored, false);
    assert.equal("total_input_tokens" in stored, false);

    report({ ...payload, conversation_id: "../escape" }, reportDir);
    assert.deepEqual(fs.readdirSync(reportDir), ["abc-123.json"]);
  } finally {
    fs.rmSync(config, { recursive: true, force: true });
  }
});
