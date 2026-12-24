#!/usr/bin/env node
// Grok PreToolUse hook (~/.grok/hooks/docket.json). A Grok hook can block but not approve ("allow"
// only means "not blocked"), so Docket's "Decline" denies and everything else, its "Continue" included,
// prints {"decision":"defer"}: Grok's normal permission flow, as if no hook had answered.
import path from "node:path";
import { pathToFileURL } from "node:url";
import { readStdin } from "../limits.mjs";
import { requestApproval } from "../approvals.mjs";

export const WAIT_MS = 45_000;
const DEFER = { decision: "defer" };

// Shell, file write/edit/delete and MCP (`server__tool`, or the use_tool dispatcher) are risky;
// names as `grok -p --output-format streaming-json` lists them.
const RISKY = /^(run_terminal_command|Shell|search_replace|hashline_edit|write|Write|StrReplace|EditNotebook|Delete|delete_file|use_tool|CallMcpTool)$|__/;

export function isRisky(name) {
  return RISKY.test(name);
}

export function inputSummary(input) {
  if (!input || typeof input !== "object") return null;
  const value = input.command ?? input.file_path ?? input.target_file ?? input.path ?? input.target_notebook ?? input.url ?? input.query;
  return typeof value === "string" ? value : JSON.stringify(input);
}

export async function decide(payload, options) {
  const tool = payload?.toolName;
  // Bypass mode means "never ask me"; holding the call for Docket would only slow it down.
  if (typeof tool !== "string" || payload.permissionMode === "bypassPermissions") return DEFER;
  const behavior = await requestApproval({
    provider: "grok",
    session_id: payload.sessionId ?? payload.session_id,
    cwd: payload.cwd,
    tool_name: tool,
    summary: inputSummary(payload.toolInput),
    risky: isRisky(tool),
  }, { waitMs: WAIT_MS, ...options });
  return behavior === "deny" ? { decision: "deny", reason: "Declined in Docket." } : DEFER;
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  let output = DEFER;
  try {
    output = await decide(await readStdin(16 * 1024 * 1024));
  } catch {
    // Never allow on error; defer is Grok's own flow.
  }
  process.stdout.write(JSON.stringify(output));
}
