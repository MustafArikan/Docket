#!/usr/bin/env node
// Grok `[ui.status_line] type = "command"` reporter: stores the context % Docket shows (src-tauri/src/live/grok.rs).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { randomUUID } from "node:crypto";
import { pathToFileURL } from "node:url";
import { readStdin } from "../limits.mjs";

function configDir() {
  const configured = process.platform === "win32" ? process.env.APPDATA : process.env.XDG_CONFIG_HOME;
  if (configured && path.isAbsolute(configured)) return configured;
  if (process.platform === "win32") return path.join(os.homedir(), "AppData", "Roaming");
  if (process.platform === "darwin") return path.join(os.homedir(), "Library", "Application Support");
  return path.join(os.homedir(), ".config");
}

function clean(value, max = 128) {
  return typeof value === "string" ? [...value].filter((char) => !/\p{Cc}/u.test(char)).slice(0, max).join("") || null : null;
}

function percent(value) {
  return Number.isFinite(value) && value >= 0 && value <= 100 ? value : null;
}

export function report(payload, presenceDir = path.join(configDir(), "dev.mustafarikan.docket", "grok-presence")) {
  const sessionId = payload?.session_id;
  if (typeof sessionId !== "string" || !/^[A-Za-z0-9_-]{1,128}$/.test(sessionId)) return;
  const record = {
    session_id: sessionId,
    model: clean(payload.model?.display_name || payload.model?.id),
    context_percent: percent(payload.context_window?.used_percentage),
    // Grok sends `turn` only while a turn runs, and re-runs the script at turn start and end.
    working: Number.isFinite(payload.turn?.started_at_ms),
    observed_at: Date.now(),
  };
  fs.mkdirSync(presenceDir, { recursive: true, mode: 0o700 });
  const file = path.join(presenceDir, `${sessionId}.json`);
  const temporary = `${file}.${process.pid}.${randomUUID()}.tmp`;
  try {
    fs.writeFileSync(temporary, JSON.stringify(record), { flag: "wx", mode: 0o600 });
    fs.renameSync(temporary, file);
  } catch (error) {
    try { fs.unlinkSync(temporary); } catch {}
    throw error;
  }
}

// The row replaces Grok's built-in one, so print its default items: cwd │ model │ context.
export function line(payload) {
  const cwd = clean(payload?.workspace?.current_dir || payload?.cwd, 4096);
  const context = percent(payload?.context_window?.used_percentage);
  return [cwd && path.basename(cwd), clean(payload?.model?.display_name), context === null ? null : `${context}% ctx`]
    .filter(Boolean).join(" │ ") || "Docket";
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  let payload = null;
  try {
    payload = await readStdin();
    report(payload);
  } catch {
    // Status-line reporting must not break Grok's interactive session.
  }
  process.stdout.write(`${line(payload)}\n`);
}
