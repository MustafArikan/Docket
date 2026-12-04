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
