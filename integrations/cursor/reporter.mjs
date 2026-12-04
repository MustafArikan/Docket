#!/usr/bin/env node
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const MAX_INPUT = 1024 * 1024;
const MAX_REPORT = 8 * 1024;
const SESSION_ID = /^[A-Za-z0-9_-]{1,128}$/;
const ALLOWED_EVENTS = new Map([
  ["sessionStart", "idle"],
  ["beforeSubmitPrompt", "working"],
  ["stop", "idle"],
]);

export function configDir(env = process.env, platform = process.platform) {
  let root;
  if (platform === "win32") root = env.APPDATA;
  else if (platform === "darwin") root = env.HOME && path.join(env.HOME, "Library", "Application Support");
  else root = env.XDG_CONFIG_HOME || (env.HOME && path.join(env.HOME, ".config"));
  if (!root || !path.isAbsolute(root)) return null;
  root = path.resolve(root);
  return root === path.parse(root).root ? null : root;
}

function label(value) {
  return typeof value === "string" && value.trim() && value.length <= 160 && !/[\u0000-\u001f\u007f]/.test(value)
    ? value.trim() : null;
}

function readInput() {
  const buffer = Buffer.alloc(MAX_INPUT + 1);
  let size = 0;
  while (size < buffer.length) {
    let read;
    try {
      read = fs.readSync(0, buffer, size, buffer.length - size, null);
    } catch {
      return null;
    }
    if (read === 0) break;
    size += read;
  }
  if (size > MAX_INPUT) return null;
  try {
    const input = JSON.parse(buffer.subarray(0, size).toString("utf8"));
    return input && typeof input === "object" && !Array.isArray(input) ? input : null;
  } catch {
    return null;
  }
}

function validExisting(target, id) {
  let fd;
  try {
    const stat = fs.lstatSync(target);
    if (!stat.isFile() || stat.isSymbolicLink() || stat.size > MAX_REPORT) return null;
    fd = fs.openSync(target, fs.constants.O_RDONLY | (fs.constants.O_NOFOLLOW ?? 0));
    const buffer = Buffer.alloc(MAX_REPORT + 1);
    let size = 0;
    while (size < buffer.length) {
      const read = fs.readSync(fd, buffer, size, buffer.length - size, null);
      if (read === 0) break;
      size += read;
    }
    if (size > MAX_REPORT) return null;
    const row = JSON.parse(buffer.subarray(0, size).toString("utf8"));
    return row?.session_id === id ? row : null;
  } catch {
    return null;
  } finally {
    if (fd !== undefined) fs.closeSync(fd);
  }
}

function atomicWrite(target, data, directory) {
  const temporary = path.join(directory, `.cursor-${process.pid}-${crypto.randomUUID()}.tmp`);
  let fd;
  try {
    fd = fs.openSync(temporary, "wx", 0o600);
    fs.writeFileSync(fd, data);
    fs.closeSync(fd);
    fd = undefined;
    fs.renameSync(temporary, target);
  } finally {
    if (fd !== undefined) fs.closeSync(fd);
    try { fs.unlinkSync(temporary); } catch {}
  }
}

export function report(event, root = configDir(), env = process.env) {
  // Grok also runs ~/.cursor/hooks.json; its sessions are read from Grok's own files instead.
  if (env.GROK_SESSION_ID || env.GROK_HOOK_EVENT) return;
  const eventName = event?.hook_event_name;
  const sessionId = event?.conversation_id || event?.session_id;
  if (typeof sessionId !== "string" || !SESSION_ID.test(sessionId)) return;
  if (!root || !path.isAbsolute(root) || path.resolve(root) === path.parse(path.resolve(root)).root) return;
  const reportDirectory = path.join(path.resolve(root), "dev.mustafarikan.docket", "cursor-presence");
  const target = path.join(reportDirectory, `${sessionId}.json`);
  if (eventName === "sessionEnd") {
    try { fs.unlinkSync(target); } catch {}
    return;
  }
  const status = ALLOWED_EVENTS.get(eventName);
  if (!status) return;

  const roots = event.workspace_roots;
  const project = Array.isArray(roots) && typeof roots[0] === "string"
    ? label(path.basename(roots[0])) : null;
  const old = validExisting(target, sessionId);
  const row = {
    session_id: sessionId,
    updated_at: Math.floor(Date.now() / 1000),
    status,
    project,
    model: label(event.model_id || event.model) || old?.model || null,
  };
  const contents = JSON.stringify(row);
  if (Buffer.byteLength(contents) > MAX_REPORT) return;
  fs.mkdirSync(reportDirectory, { recursive: true, mode: 0o700 });
  atomicWrite(target, contents, reportDirectory);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const input = readInput();
    if (input) report(input);
  } catch {
    // Optional presence reporting must never interrupt Cursor.
  } finally {
    if (process.argv[2] === "before-submit") process.stdout.write('{"continue":true}');
  }
}
