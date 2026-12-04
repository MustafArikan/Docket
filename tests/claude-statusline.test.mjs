import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("../integrations/claude/statusline.mjs", import.meta.url));
const payload = {
  model: { id: "claude-opus", display_name: "Opus" },
  context_window: { used_percentage: 8, total_input_tokens: 15500 },
  rate_limits: {
    five_hour: { used_percentage: 23.5, resets_at: 1738425600 },
    seven_day: { used_percentage: 41.2, resets_at: 1738857600 },
    spend_limit: { used_percentage: 62.8, used_usd: 314.12 },
  },
  transcript_path: "/private/transcript.jsonl",
};

function run(cache, input) {
  return spawnSync(process.execPath, [script], {
    input, encoding: "utf8", env: { ...process.env, XDG_CACHE_HOME: cache, XDG_CONFIG_HOME: cache },
  });
}

test("Claude status line stores only the rate-limit subset and prints a short line", { skip: process.platform !== "linux" }, () => {
  const cache = fs.mkdtempSync(path.join(os.tmpdir(), "docket-claude-"));
  const file = path.join(cache, "docket", "claude-limits.json");
  try {
    const result = run(cache, JSON.stringify(payload));
    assert.equal(result.status, 0);
    assert.equal(result.stdout, "Opus · bağlam %8 · 5s %77 kaldı · hafta %59 kaldı");
    const stored = JSON.parse(fs.readFileSync(file, "utf8"));
    assert.deepEqual(Object.keys(stored).sort(), ["five_hour", "observed_at", "seven_day"]);
    assert.deepEqual(stored.five_hour, { used_percentage: 23.5, resets_at: 1738425600 });
    assert.deepEqual(stored.seven_day, { used_percentage: 41.2, resets_at: 1738857600 });
    assert.equal(fs.statSync(file).mode & 0o777, 0o600);
    assert.deepEqual(fs.readdirSync(path.dirname(file)), ["claude-limits.json"], "no temp file left behind");

    // A payload without rate_limits keeps the last known file instead of erasing it.
    const before = fs.readFileSync(file, "utf8");
    assert.equal(run(cache, JSON.stringify({ model: { display_name: "Opus" } })).stdout, "Opus");
    assert.equal(fs.readFileSync(file, "utf8"), before);

    // Broken input still prints something and never throws into Claude's UI.
    const broken = run(cache, "{not json");
    assert.equal(broken.status, 0);
    assert.equal(broken.stdout, "Claude Code");
  } finally {
    fs.rmSync(cache, { recursive: true, force: true });
  }
});

test("out-of-range percentages are dropped, not clamped", async () => {
  const { report } = await import(`${new URL("../integrations/claude/statusline.mjs", import.meta.url).href}?t=${Date.now()}`);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "docket-claude-"));
  const file = path.join(dir, "claude-limits.json");
  try {
    const limits = report({ rate_limits: { five_hour: { used_percentage: 140, resets_at: 1 }, seven_day: { used_percentage: "5" } } }, file);
    assert.deepEqual(limits, { fiveHour: null, sevenDay: null });
    assert.equal(fs.existsSync(file), false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("Claude status line records only session context use, owner-only", { skip: process.platform === "win32" }, async () => {
  const { reportContext } = await import(`${new URL("../integrations/claude/statusline.mjs", import.meta.url).href}?c=${Date.now()}`);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "docket-claude-"));
  try {
    assert.equal(reportContext({ ...payload, session_id: "abc-1" }, dir, 5000), true);
    const file = path.join(dir, "abc-1.json");
    assert.deepEqual(JSON.parse(fs.readFileSync(file, "utf8")), { session_id: "abc-1", context_percent: 8, observed_at: 5000 });
    assert.equal(fs.statSync(file).mode & 0o777, 0o600);
    assert.equal(reportContext({ ...payload, session_id: "../x" }, dir), false);
    assert.equal(reportContext({ session_id: "abc-2", context_window: { used_percentage: 140 } }, dir), false);
    assert.equal(reportContext({ session_id: "abc-3" }, dir), false);
    assert.deepEqual(fs.readdirSync(dir), ["abc-1.json"]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
