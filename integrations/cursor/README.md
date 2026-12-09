# Cursor IDE presence for Docket

This optional integration reports locally open Cursor Agent conversations to Docket. It stores only the conversation ID, a short workspace folder name, selected model label, current idle/working state, and last hook time. At each `stop` hook it also appends the generation ID, time, model label and token counts (input, output, cache read/write) to `dev.mustafarikan.docket/cursor-usage.jsonl` (owner-only, deduplicated by generation, oldest lines dropped past ~2 MB) for Docket's token chart. It does not collect prompts, file contents, transcripts, credentials, or email. Approvals are a separate, optional hook (below).

## Install manually

The reporter uses Node.js 22 or newer, which the Docket project already requires. Copy `reporter.mjs` to a stable local path. Then merge these hook entries into Cursor's existing `~/.cursor/hooks.json`; preserve any existing entries and use the absolute path to the copied script.

```json
{
  "version": 1,
  "hooks": {
    "sessionStart": [{ "command": "node /absolute/path/to/reporter.mjs" }],
    "beforeSubmitPrompt": [{ "command": "node /absolute/path/to/reporter.mjs before-submit" }],
    "stop": [{ "command": "node /absolute/path/to/reporter.mjs" }],
    "sessionEnd": [{ "command": "node /absolute/path/to/reporter.mjs" }]
  }
}
```

On Windows, use a command such as `node C:\path\to\reporter.mjs`. Cursor reloads hook configuration automatically. Start a new Agent conversation to report it. Remove only these entries from `hooks.json` and delete the copied script to uninstall.

## Behavior and limits

- `sessionStart` registers a conversation as idle; `beforeSubmitPrompt` marks it working; `stop` marks it idle; `sessionEnd` removes it.
- `beforeSubmitPrompt` is a synchronous Cursor hook that receives the prompt. The reporter discards prompt text and always returns `continue: true`; it stores only lifecycle metadata.
- Reports are written atomically under the platform config directory at `dev.mustafarikan.docket/cursor-presence/`, with owner-only file permissions where supported.
- Docket ignores reports older than 24 hours. This expiry recovers from a Cursor crash that prevents `sessionEnd`, but an open chat untouched for a day disappears until another hook fires.
- Hooks do not enumerate chats that were already open before installation. Hook availability and event delivery depend on Cursor version and configuration. Cloud Agent activity is not reported by this local user hook.
- The workspace path is reduced to its final folder name. Model names and folder names are treated as untrusted labels and bounded before storage/display.

## Approvals in Docket (optional)

`approval.mjs` sends shell commands (`beforeShellExecution`) and MCP calls (`beforeMCPExecution`) to Docket's "İzin ver / Reddet" card through `../approvals.mjs`. Add to `hooks.json`, keeping the reporter entries:

```json
"beforeShellExecution": [{ "command": "node /absolute/path/to/approval.mjs", "timeout": 60 }],
"beforeMCPExecution": [{ "command": "node /absolute/path/to/approval.mjs", "timeout": 60 }]
```

Cursor runs the command when a hook times out or prints nothing, so the hook waits at most 45 s and otherwise prints `{"permission":"ask"}` (Cursor's own prompt): when Docket is closed, on timeout and on any error. `beforeReadFile` is not hooked because it cannot ask. Under Grok (which also reads this file) it skips Docket and prints `ask`.
