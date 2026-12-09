import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// A throwaway per-user config directory plus the env that makes the integration scripts use it.
// Linux reads XDG_CONFIG_HOME, Windows APPDATA, macOS ~/Library/Application Support (via HOME).
export function configRoot(prefix = "docket-config-") {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  const root = process.platform === "darwin" ? path.join(home, "Library", "Application Support") : home;
  fs.mkdirSync(root, { recursive: true });
  return { home, root, env: envFor(root), cleanup: () => removeConfigRoot(root) };
}

export function removeConfigRoot(root) {
  const home = process.platform === "darwin" ? path.resolve(root, "..", "..") : root;
  fs.rmSync(home, { recursive: true, force: true });
}

export function envFor(root) {
  const home = process.platform === "darwin" ? path.resolve(root, "..", "..") : root;
  return { HOME: home, USERPROFILE: home, APPDATA: root, XDG_CONFIG_HOME: root };
}

