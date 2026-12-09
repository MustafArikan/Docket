// Shared approval bridge for hook-based agents. Docket side: src-tauri/src/live/approvals.rs.
// A hook calls requestApproval(); it returns "allow", "deny" or null. null means "no decision", and
// each adapter prints its own tool's fallback for it (Claude: nothing; Cursor/Antigravity: "ask";
// Grok: "defer"). Nothing here ever allows on its own. A request with `risky: false` gets null at once
// when Docket's "Onay kapsamı" is "Sadece riskli" (docket.alive: {"scope":"risky"}). Tools that
// fail open on hook timeout must pass waitMs well below that timeout. PreToolUse-style hooks run on every tool call, so the
// "Docket not running" path is a single lstat.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { configDir } from "./cursor/reporter.mjs";

const HEARTBEAT = "docket.alive";
const HEARTBEAT_MAX_AGE_MS = 10_000; // Docket refreshes it every 3 s.
const MAX_DECISION = 4 * 1024;
const SESSION_ID = /^[A-Za-z0-9_-]{1,128}$/;
const PROVIDER = /^[a-z]{1,32}$/;

export function approvalsDir(root = configDir()) {
  return root ? path.join(path.resolve(root), "dev.mustafarikan.docket", "approvals") : null;
}

export function timeoutMs(env = process.env) {
  const seconds = Number(env.DOCKET_APPROVAL_TIMEOUT);
  return Number.isFinite(seconds) && seconds >= 1 && seconds <= 3600 ? seconds * 1000 : 120_000;
}

export function docketRunning(directory, now = Date.now()) {
  try {
    const stat = fs.lstatSync(path.join(directory, HEARTBEAT));
    return stat.isFile() && Math.abs(now - stat.mtimeMs) <= HEARTBEAT_MAX_AGE_MS;
  } catch {
    return false;
  }
}

// Unreadable or old (plain timestamp) heartbeat = "all", the default.
export function approvalScope(directory) {
  try {
    return JSON.parse(fs.readFileSync(path.join(directory, HEARTBEAT), "utf8"))?.scope === "risky" ? "risky" : "all";
  } catch {
    return "all";
  }
}

// One-line, short, and without obvious secrets: the text is shown on screen and stored on disk.
export function summary(value, max = 200) {
  if (typeof value !== "string") return null;
  const text = value
    .replace(/[\p{Cc}\s]+/gu, " ")
    .replace(/\b([A-Za-z_][A-Za-z0-9_]*=)(?:"[^"]*"|'[^']*'|\S+)/g, "$1***")
    .replace(/\b(bearer|token|password|passwd|secret|api[-_]?key)(\s*[:= ]\s*)(?!\*\*\*)\S+/gi, "$1$2***")
    .trim();
  if (!text) return null;
  return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}

function writePrivate(target, data) {
  const temporary = `${target}.${process.pid}.${crypto.randomUUID()}.tmp`;
  try {
    fs.writeFileSync(temporary, data, { flag: "wx", mode: 0o600 });
    fs.renameSync(temporary, target);
  } finally {
    try { fs.unlinkSync(temporary); } catch {}
  }
}

function readDecision(file) {
  let stat;
  try {
    stat = fs.lstatSync(file);
  } catch {
    return undefined; // Not answered yet.
  }
  try {
    if (!stat.isFile() || stat.size > MAX_DECISION) return null;
    const behavior = JSON.parse(fs.readFileSync(file, "utf8"))?.behavior;
    return behavior === "allow" || behavior === "deny" ? behavior : null;
  } catch {
    return null;
  }
}

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

export async function requestApproval(request, { root = configDir(), env = process.env, pollMs = 200, waitMs = timeoutMs(env) } = {}) {
  const directory = approvalsDir(root);
  if (!directory || !PROVIDER.test(request?.provider ?? "") || !docketRunning(directory)) return null;
  if (request.risky === false && approvalScope(directory) === "risky") return null;

  const id = crypto.randomUUID();
  const requestFile = path.join(directory, `${id}.json`);
  const decisionFile = path.join(directory, `${id}.decision.json`);
  const cleanup = () => {
    for (const file of [requestFile, decisionFile]) try { fs.unlinkSync(file); } catch {}
  };
  // The agent kills a hook that outlives its own timeout; leave nothing behind.
  const onSignal = () => { cleanup(); process.exit(0); };
  const signals = ["SIGTERM", "SIGINT", "SIGHUP"];
  for (const signal of signals) process.on(signal, onSignal);

  try {
    writePrivate(requestFile, JSON.stringify({
      id,
      provider: request.provider,
      session_id: SESSION_ID.test(request.session_id ?? "") ? request.session_id : "",
      cwd: typeof request.cwd === "string" ? request.cwd.slice(0, 4096) : null,
      tool_name: summary(request.tool_name, 80) ?? "?",
      summary: summary(request.summary),
      created_at: Math.floor(Date.now() / 1000),
      hook_pid: process.pid,
    }));
    const deadline = Date.now() + Math.min(waitMs, timeoutMs(env));
    while (Date.now() < deadline) {
      const decision = readDecision(decisionFile);
      if (decision !== undefined) return decision;
      if (!docketRunning(directory)) return null;
      await sleep(pollMs);
    }
    return null;
  } catch {
    return null;
  } finally {
    cleanup();
    for (const signal of signals) process.off(signal, onSignal);
  }
}
