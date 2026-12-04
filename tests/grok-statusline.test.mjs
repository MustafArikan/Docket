import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { line, report } from "../integrations/grok/statusline.mjs";

const payload = {
  session_id: "4509b2c9-17ce",
  cwd: "/work/docket",
  workspace: { current_dir: "/work/docket" },
  model: { id: "grok-4.7", display_name: "Grok 4.7" },
  context_window: { used_percentage: 12, context_tokens: 1000, session_usage: { input_tokens: 9 } },
  turn: { started_at_ms: 1796389835598 },
  transcript_path: "/private/updates.jsonl",
};

test("Grok status line stores only context, model and turn state; skips unsafe IDs", t => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "docket-grok-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  report(payload, dir);
  const stored = JSON.parse(fs.readFileSync(path.join(dir, "4509b2c9-17ce.json"), "utf8"));
  assert.deepEqual(Object.keys(stored).sort(), ["context_percent", "model", "observed_at", "session_id", "working"]);
  assert.equal(stored.context_percent, 12);
  assert.equal(stored.model, "Grok 4.7");
  assert.equal(stored.working, true);
  report({ ...payload, turn: undefined, context_window: { used_percentage: 140 } }, dir);
  const idle = JSON.parse(fs.readFileSync(path.join(dir, "4509b2c9-17ce.json"), "utf8"));
  assert.equal(idle.working, false);
  assert.equal(idle.context_percent, null);
  report({ ...payload, session_id: "../escape" }, dir);
  assert.deepEqual(fs.readdirSync(dir), ["4509b2c9-17ce.json"]);
  assert.equal(line(payload), "docket │ Grok 4.7 │ 12% ctx");
});

test("Grok status line prints a row even when the payload is unusable", t => {
  const config = fs.mkdtempSync(path.join(os.tmpdir(), "docket-grok-"));
  t.after(() => fs.rmSync(config, { recursive: true, force: true }));
  const script = fileURLToPath(new URL("../integrations/grok/statusline.mjs", import.meta.url));
  const run = spawnSync(process.execPath, [script], { input: "{not json", env: { ...process.env, XDG_CONFIG_HOME: config } });
  assert.equal(run.status, 0);
  assert.equal(run.stdout.toString(), "Docket\n");
  const ok = spawnSync(process.execPath, [script], { input: JSON.stringify(payload), env: { ...process.env, XDG_CONFIG_HOME: config } });
  assert.equal(ok.stdout.toString(), "docket │ Grok 4.7 │ 12% ctx\n");
  assert.equal(fs.existsSync(path.join(config, "dev.mustafarikan.docket", "grok-presence", "4509b2c9-17ce.json")), true);
});
