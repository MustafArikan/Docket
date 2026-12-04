// Shared by the status-line reporters: writes the limits file Docket reads (src-tauri/src/usage.rs).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { randomUUID } from "node:crypto";

export function cacheDir() {
  if (process.platform === "win32") return process.env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local");
  if (process.platform === "darwin") return path.join(os.homedir(), "Library", "Caches");
  const configured = process.env.XDG_CACHE_HOME;
  return configured && path.isAbsolute(configured) ? configured : path.join(os.homedir(), ".cache");
}

export function limitsFile(provider) {
  return path.join(cacheDir(), "docket", `${provider}-limits.json`);
}

export function limitWindow(usedPercentage, resetsAt) {
  if (!Number.isFinite(usedPercentage) || usedPercentage < 0 || usedPercentage > 100) return null;
  return { used_percentage: usedPercentage, resets_at: Number.isFinite(resetsAt) && resetsAt > 0 ? Math.floor(resetsAt) : null };
}

// Atomic replace: a reader never sees a half-written file, and parallel sessions cannot interleave.
export function writeLimits(file, fiveHour, sevenDay, now = Date.now()) {
  if (!fiveHour && !sevenDay) return false;
  const bytes = JSON.stringify({ observed_at: Math.floor(now / 1000), five_hour: fiveHour, seven_day: sevenDay });
  fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o700 });
  const temporary = `${file}.${process.pid}.${randomUUID()}.tmp`;
  try {
    fs.writeFileSync(temporary, bytes, { flag: "wx", mode: 0o600 });
    fs.renameSync(temporary, file);
  } catch (error) {
    try { fs.unlinkSync(temporary); } catch {}
    throw error;
  }
  return true;
}

export async function readStdin(max = 64 * 1024) {
  const chunks = [];
  let size = 0;
  for await (const chunk of process.stdin) {
    size += chunk.length;
    if (size > max) throw new Error("status payload too large");
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString("utf8"));
}
