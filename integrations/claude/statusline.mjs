#!/usr/bin/env node
// Claude Code statusLine command: saves the subscription limits for Docket and prints the status bar text.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { randomUUID } from "node:crypto";
import { pathToFileURL } from "node:url";
import { limitWindow, limitsFile, readStdin, writeLimits } from "../limits.mjs";

export function report(payload, file = limitsFile("claude"), now = Date.now()) {
  const rate = payload?.rate_limits;
  const fiveHour = limitWindow(rate?.five_hour?.used_percentage, rate?.five_hour?.resets_at);
  const sevenDay = limitWindow(rate?.seven_day?.used_percentage, rate?.seven_day?.resets_at);
  // No rate_limits (API key, or before the first response): keep the last known file.
  writeLimits(file, fiveHour, sevenDay, now);
  return { fiveHour, sevenDay };
}

function configDir() {
  const configured = process.platform === "win32" ? process.env.APPDATA : process.env.XDG_CONFIG_HOME;
  if (configured && path.isAbsolute(configured)) return configured;
  if (process.platform === "win32") return path.join(os.homedir(), "AppData", "Roaming");
  if (process.platform === "darwin") return path.join(os.homedir(), "Library", "Application Support");
  return path.join(os.homedir(), ".config");
}

// Per-session context use for Docket's session row (src-tauri/src/claude.rs); nothing else from the payload.
export function reportContext(payload, directory = path.join(configDir(), "dev.mustafarikan.docket", "claude-presence"), now = Date.now()) {
  const sessionId = payload?.session_id;
  const percent = payload?.context_window?.used_percentage;
  if (typeof sessionId !== "string" || !/^[A-Za-z0-9_-]{1,128}$/.test(sessionId)) return false;
  if (!Number.isFinite(percent) || percent < 0 || percent > 100) return false;
  fs.mkdirSync(directory, { recursive: true, mode: 0o700 });
  const file = path.join(directory, `${sessionId}.json`);
  const temporary = `${file}.${process.pid}.${randomUUID()}.tmp`;
  try {
    fs.writeFileSync(temporary, JSON.stringify({ session_id: sessionId, context_percent: percent, observed_at: now }), { flag: "wx", mode: 0o600 });
    fs.renameSync(temporary, file);
  } catch (error) {
    try { fs.unlinkSync(temporary); } catch {}
    throw error;
  }
  return true;
}

export function statusText(payload, { fiveHour, sevenDay }) {
  const remaining = window => `%${Math.round(100 - window.used_percentage)} kaldı`;
  const model = payload?.model?.display_name || payload?.model?.id;
  const context = payload?.context_window?.used_percentage;
  return [
    typeof model === "string" ? model.replace(/\p{Cc}/gu, "").slice(0, 40) : null,
    Number.isFinite(context) ? `bağlam %${Math.round(context)}` : null,
    fiveHour ? `5s ${remaining(fiveHour)}` : null,
    sevenDay ? `hafta ${remaining(sevenDay)}` : null,
  ].filter(Boolean).join(" · ") || "Claude Code";
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  let text = "Claude Code";
  try {
    const payload = await readStdin();
    let limits = { fiveHour: null, sevenDay: null };
    try {
      limits = report(payload);
    } catch {
      // A failed cache write must not blank the status bar.
    }
    try { reportContext(payload); } catch {}
    text = statusText(payload, limits);
  } catch {}
  process.stdout.write(text);
}
