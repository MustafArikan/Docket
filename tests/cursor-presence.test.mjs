import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { configDir, report } from "../integrations/cursor/reporter.mjs";

test("Cursor hooks report lifecycle metadata without losing the known model", t => {
  const config = fs.mkdtempSync(path.join(os.tmpdir(), "docket-cursor-"));
  t.after(() => fs.rmSync(config, { recursive: true, force: true }));
  const directory = path.join(config, "dev.mustafarikan.docket", "cursor-presence");
  const target = path.join(directory, "chat_1.json");

  report({
    hook_event_name: "sessionStart",
    session_id: "chat_1",
    workspace_roots: [path.join(os.tmpdir(), "sample-repo")],
    model: "Model X",
  }, config);
  const started = JSON.parse(fs.readFileSync(target, "utf8"));
  assert.equal(started.session_id, "chat_1");
  assert.equal(Number.isInteger(started.updated_at), true);
  assert.equal(started.status, "idle");
  assert.equal(started.project, "sample-repo");
  assert.equal(started.model, "Model X");

  report({ hook_event_name: "beforeSubmitPrompt", session_id: "chat_1", prompt: "private prompt" }, config);
  const working = JSON.parse(fs.readFileSync(target, "utf8"));
  assert.equal(working.status, "working");
  assert.equal(working.model, "Model X");
  assert.equal(fs.readFileSync(target, "utf8").includes("private prompt"), false);

  report({ hook_event_name: "stop", conversation_id: "chat_1", status: "completed" }, config);
  assert.equal(JSON.parse(fs.readFileSync(target, "utf8")).status, "idle");
  report({ hook_event_name: "sessionEnd", session_id: "chat_1" }, config);
  assert.equal(fs.existsSync(target), false);
});

test("Cursor hook reporter rejects relative and filesystem-root config directories", () => {
  assert.equal(configDir({ XDG_CONFIG_HOME: "relative-config" }, "linux"), null);
  assert.equal(configDir({ XDG_CONFIG_HOME: "/" }, "linux"), null);
  assert.equal(configDir({ APPDATA: "relative-config" }, "win32"), null);
});

test("Cursor hook reporter rejects unsafe IDs before creating a report directory", t => {
  const config = fs.mkdtempSync(path.join(os.tmpdir(), "docket-cursor-"));
  t.after(() => fs.rmSync(config, { recursive: true, force: true }));
  report({ hook_event_name: "sessionStart", session_id: "../escape" }, config);
  assert.equal(fs.existsSync(path.join(config, "dev.mustafarikan.docket")), false);
});

test("Cursor hook reporter ignores hooks that Grok runs from ~/.cursor/hooks.json", t => {
  const config = fs.mkdtempSync(path.join(os.tmpdir(), "docket-cursor-"));
  t.after(() => fs.rmSync(config, { recursive: true, force: true }));
  const event = { hook_event_name: "sessionStart", session_id: "grok_1" };
  report(event, config, { GROK_SESSION_ID: "grok_1" });
  report(event, config, { GROK_HOOK_EVENT: "session_start" });
  assert.equal(fs.existsSync(path.join(config, "dev.mustafarikan.docket")), false);
  report(event, config, {});
  assert.equal(fs.existsSync(path.join(config, "dev.mustafarikan.docket", "cursor-presence", "grok_1.json")), true);
});

test("Cursor stop hook appends one owner-only usage line per generation and caps the file", { skip: process.platform === "win32" }, t => {
  const config = fs.mkdtempSync(path.join(os.tmpdir(), "docket-cursor-"));
  t.after(() => fs.rmSync(config, { recursive: true, force: true }));
  const file = path.join(config, "dev.mustafarikan.docket", "cursor-usage.jsonl");
  report({ hook_event_name: "sessionStart", session_id: "chat_1", model: "Model X" }, config);
  const stop = {
    hook_event_name: "stop", conversation_id: "chat_1", generation_id: "gen_1", status: "completed",
    input_tokens: 10, output_tokens: 4, cache_read_tokens: 20, cache_write_tokens: 1, user_email: "a@b.c",
  };
  report(stop, config);
  report(stop, config);
  const lines = fs.readFileSync(file, "utf8").trim().split("\n").map(line => JSON.parse(line));
  assert.equal(lines.length, 1, "same generation is recorded once");
  assert.deepEqual(Object.keys(lines[0]).sort(),
    ["cache_read_tokens", "cache_write_tokens", "generation_id", "input_tokens", "model", "output_tokens", "timestamp"]);
  assert.equal(lines[0].model, "Model X", "falls back to the model seen at session start");
  assert.equal(fs.statSync(file).mode & 0o777, 0o600);

  report({ hook_event_name: "stop", conversation_id: "chat_1", generation_id: "gen_2" }, config);
  assert.equal(fs.readFileSync(file, "utf8").trim().split("\n").length, 1, "no token counts, no line");

  fs.writeFileSync(file, `${JSON.stringify({ generation_id: "old", pad: "x".repeat(1024 * 1024) })}\n`.repeat(2));
  report({ ...stop, generation_id: "gen_3" }, config);
  const capped = fs.readFileSync(file, "utf8").trim().split("\n");
  assert.ok(fs.statSync(file).size <= 2 * 1024 * 1024);
  assert.equal(JSON.parse(capped.at(-1)).generation_id, "gen_3");
});
