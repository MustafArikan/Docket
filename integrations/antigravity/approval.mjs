#!/usr/bin/env node
// Antigravity CLI (agy) PreToolUse hook (~/.gemini/config/hooks.json): asks Docket "İzin ver / Reddet".
// Without a Docket decision it prints {"decision":"ask"}: agy's own prompt (and its "Always Allow"
// cache) decides. agy kills a hook after 30 s by default, so it waits well under that.
import path from "node:path";
import { pathToFileURL } from "node:url";
import { readStdin } from "../limits.mjs";
import { requestApproval } from "../approvals.mjs";

export const WAIT_MS = 20_000;
const ASK = { decision: "ask" };

// agy names tools like run_command, read_file, write_to_file (seen live; the rest from the binary).
const RISKY = /^(run_command|send_command_input|shell_exec|write_to_file|write_file|create_file|edit_file|apply_patch|replace_file_content|multi_replace_file_content|delete_file|delete_directory|rename_file|move_file|move|write_blob|file_change|propose_code|edit_notebook|execute_notebook)$|^mcp/;

export function isRisky(name) {
  return RISKY.test(name);
}

export function insideOtherTool(env = process.env) {
  return Boolean(env.GROK_SESSION_ID || env.GROK_HOOK_EVENT);
}

export function argsSummary(args) {
  if (!args || typeof args !== "object") return null;
  const value = args.CommandLine ?? args.TargetFile ?? args.AbsolutePath ?? args.SourcePath ?? args.DirectoryPath
    ?? args.Path ?? args.Url ?? args.Query;
  return typeof value === "string" ? value : JSON.stringify(args);
}

export async function decide(payload, options) {
  const call = payload?.toolCall;
  if (payload?.hookEventName !== "PreToolUse" || typeof call?.name !== "string") return ASK;
  const behavior = await requestApproval({
    provider: "antigravity",
    session_id: payload.conversationId,
    cwd: typeof payload.cwd === "string" ? payload.cwd : payload.workspacePaths?.[0],
    tool_name: call.name,
    summary: argsSummary(call.args),
    risky: isRisky(call.name),
  }, { waitMs: WAIT_MS, ...options });
  if (behavior === "allow") return { decision: "allow" };
  if (behavior === "deny") return { decision: "deny", reason: "Docket'ten reddedildi." };
  return ASK;
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  let output = ASK;
  try {
    if (!insideOtherTool()) output = await decide(await readStdin(16 * 1024 * 1024));
  } catch {
    // Never allow on error.
  }
  process.stdout.write(JSON.stringify(output));
}
