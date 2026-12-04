#!/usr/bin/env node
// Claude Code PermissionRequest hook: asks Docket "İzin ver / Reddet". Prints nothing (Claude's own
// prompt applies) when Docket is closed, on timeout, or on any error.
import path from "node:path";
import { pathToFileURL } from "node:url";
import { readStdin } from "../limits.mjs";
import { requestApproval } from "../approvals.mjs";

// Allowing these needs updatedInput (the user's answers), which Docket cannot supply.
const NATIVE_ONLY = new Set(["AskUserQuestion", "ExitPlanMode"]);

export function toolSummary(input) {
  if (!input || typeof input !== "object") return null;
  const value = input.command ?? input.file_path ?? input.notebook_path ?? input.url ?? input.query ?? input.pattern ?? input.path;
  return typeof value === "string" ? value : null;
}

export async function decide(payload, options) {
  if (payload?.hook_event_name !== "PermissionRequest" || typeof payload.tool_name !== "string"
    || NATIVE_ONLY.has(payload.tool_name)) return null;
  const behavior = await requestApproval({
    provider: "claude",
    session_id: payload.session_id,
    cwd: payload.cwd,
    tool_name: payload.tool_name,
    summary: toolSummary(payload.tool_input),
  }, options);
  if (!behavior) return null;
  return {
    hookSpecificOutput: {
      hookEventName: "PermissionRequest",
      decision: behavior === "allow" ? { behavior } : { behavior, message: "Docket'ten reddedildi." },
    },
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const output = await decide(await readStdin(16 * 1024 * 1024));
    if (output) process.stdout.write(JSON.stringify(output));
  } catch {
    // No output = no decision; Claude Code falls back to its own prompt.
  }
}
