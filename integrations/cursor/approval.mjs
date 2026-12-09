#!/usr/bin/env node
// Cursor beforeShellExecution / beforeMCPExecution hook: asks Docket "İzin ver / Reddet".
// Cursor fails open (runs the command) on a hook timeout, crash or empty output, so every path
// that has no Docket decision prints {"permission":"ask"} and waits well under the 60 s timeout.
import path from "node:path";
import { pathToFileURL } from "node:url";
import { readStdin } from "../limits.mjs";
import { requestApproval } from "../approvals.mjs";

export const WAIT_MS = 45_000;
const ASK = { permission: "ask" };

// Grok also reads ~/.cursor/hooks.json (it skips these two keys today) and has its own Docket hook.
// There the call still gets "ask", never silence: an inherited GROK_* variable in a Cursor
// started from a Grok shell must not turn into Cursor's fail-open.
export function insideOtherTool(env = process.env) {
  return Boolean(env.GROK_SESSION_ID || env.GROK_HOOK_EVENT);
}

export async function decide(payload, options) {
  const event = payload?.hook_event_name;
  let request;
  if (event === "beforeShellExecution" && typeof payload.command === "string") {
    request = { tool_name: "Shell", summary: payload.command };
  } else if (event === "beforeMCPExecution" && typeof payload.tool_name === "string") {
    const server = typeof payload.mcp_server_name === "string" ? payload.mcp_server_name : null;
    const input = typeof payload.tool_input === "string" ? payload.tool_input : JSON.stringify(payload.tool_input ?? null);
    request = { tool_name: `MCP ${server ? `${server}: ` : ""}${payload.tool_name}`, summary: input };
  } else {
    return ASK;
  }
  const behavior = await requestApproval({
    provider: "cursor",
    session_id: payload.conversation_id,
    cwd: typeof payload.cwd === "string" && payload.cwd ? payload.cwd : payload.workspace_roots?.[0],
    risky: true, // Shell and MCP are both risky; scope never skips them.
    ...request,
  }, { waitMs: WAIT_MS, ...options });
  if (behavior === "allow") return { permission: "allow" };
  if (behavior === "deny") {
    return { permission: "deny", user_message: "Docket'ten reddedildi.", agent_message: "The user denied this in Docket." };
  }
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
