#!/usr/bin/env node
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { randomUUID } from "node:crypto";
import { pathToFileURL } from "node:url";
import { limitWindow, limitsFile, writeLimits } from "../limits.mjs";

const MAX_INPUT = 64 * 1024;
const MAX_REPORT = 4096;

function configDir() {
  const configured = process.platform === "win32" ? process.env.APPDATA : process.env.XDG_CONFIG_HOME;
  if (configured && path.isAbsolute(configured)) return configured;
  if (process.platform === "win32") return path.join(os.homedir(), "AppData", "Roaming");
  if (process.platform === "darwin") return path.join(os.homedir(), "Library", "Application Support");
  return path.join(os.homedir(), ".config");
}

async function readInput() {
  const chunks = [];
  let size = 0;
  for await (const chunk of process.stdin) {
    size += chunk.length;
    if (size > MAX_INPUT) throw new Error("status payload too large");
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString("utf8"));
}

function clean(value, max = 160) {
  return typeof value === "string" ? [...value].filter((char) => !/\p{Cc}/u.test(char)).slice(0, max).join("") : null;
}

function projectName(cwd) {
  if (typeof cwd !== "string") return null;
  return clean(cwd.replaceAll("\\", "/").split("/").filter(Boolean).at(-1), 128);
}

const readStat = (pid) => fs.readFileSync(`/proc/${pid}/stat`, "utf8");

// The agy process above this status line (possibly behind a shell), so Docket can find its tmux pane.
// Its /proc start time lets Docket reject a recycled pid. Linux only; elsewhere null.
export function agyProcess(pid = process.ppid, stat = readStat) {
  for (let depth = 0; depth < 4 && pid > 1; depth += 1) {
    let text;
    try { text = stat(pid); } catch { return null; }
    const close = text.lastIndexOf(")");
    const name = text.slice(text.indexOf("(") + 1, close);
    const fields = text.slice(close + 2).split(" ");
    if (name === "agy") return { pid, start: Number(fields[19]) };
    pid = Number(fields[1]);
  }
  return null;
}

export function report(payload, presenceDir = path.join(configDir(), "dev.mustafarikan.docket", "antigravity-presence"), agy = agyProcess()) {
  const sessionId = payload.conversation_id || payload.session_id;
  if (typeof sessionId !== "string" || !/^[A-Za-z0-9_-]{1,128}$/.test(sessionId)) return;
  const context = payload.context_window;
  const contextPercent = Number.isFinite(context?.used_percentage) && context.used_percentage >= 0 && context.used_percentage <= 100
    ? context.used_percentage
    : null;
  const record = {
    session_id: sessionId,
    title: clean(payload.conversation_title),
    project: projectName(payload.cwd),
    model: clean(payload.model?.display_name || payload.model?.id, 128),
    state: clean(payload.agent_state, 32),
    context_percent: contextPercent,
    pending_confirmation: payload.tool_confirmation_pending === true,
    observed_at: Date.now(),
    pid: agy?.pid ?? null,
    pid_start: Number.isSafeInteger(agy?.start) ? agy.start : null,
  };
  const bytes = Buffer.from(JSON.stringify(record));
  if (bytes.length > MAX_REPORT) return;

  fs.mkdirSync(presenceDir, { recursive: true, mode: 0o700 });
  const file = path.join(presenceDir, `${sessionId}.json`);
  const temporary = `${file}.${process.pid}.${randomUUID()}.tmp`;
  try {
    fs.writeFileSync(temporary, bytes, { flag: "wx", mode: 0o600 });
    fs.renameSync(temporary, file);
  } catch (error) {
    try { fs.unlinkSync(temporary); } catch {}
    throw error;
  }
}

// Google documents one weekly bucket ("gemini-weekly") with remaining_fraction and an ISO reset_time.
export function reportLimits(payload, file = limitsFile("antigravity"), now = Date.now()) {
  const bucket = payload?.quota?.["gemini-weekly"];
  const fraction = bucket?.remaining_fraction;
  if (!bucket || bucket.disabled === true || !Number.isFinite(fraction) || fraction < 0 || fraction > 1) return false;
  const reset = Date.parse(bucket.reset_time);
  const weekly = limitWindow((1 - fraction) * 100, Number.isFinite(reset) ? Math.floor(reset / 1000) : null);
  return writeLimits(file, null, weekly, now);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const payload = await readInput();
    try { reportLimits(payload); } catch {}
    report(payload);
  } catch {
    // Status-line reporting must not break Antigravity's interactive session.
  }
  process.stdout.write("Docket session monitor");
}
