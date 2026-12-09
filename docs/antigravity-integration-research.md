# Google Antigravity integration research

Research checked 2026-11-27 against Google's official Antigravity documentation. Scope is a local, opt-in Docket integration that does not install Antigravity, sign in, read credential stores, or call private endpoints.

## Findings

| Need | Supported surface | What it provides | Boundary |
|---|---|---|---|
| Run and control a Docket-managed Antigravity worker | `agy acp`, Google’s Agent Client Protocol server over stdio | ACP provides streamed tool calls and diffs, cancellation, steering, permission requests, model/thinking-level options, and listing/loading/resuming/closing ACP sessions. | Docket would start and own an ACP process. This is not a documented attach API for conversations already open in Antigravity IDE, App, or a standalone CLI TUI. [ACP docs](https://antigravity.google/docs/ide/extensions/acp/) |
| Observe an existing Antigravity CLI TUI | CLI `statusLine` callback | On state changes, Antigravity runs a configured command and sends JSON on stdin. The documented payload includes conversation/session ID, cwd, model and effort, CLI version, agent state, context/token counts, quota buckets, and `tool_confirmation_pending`. [Status-line docs](https://antigravity.google/docs/cli/statusline/) | Requires the user to opt into adding a statusLine command in CLI settings. It reports that CLI process only; it is not a general local session enumerator. Pending confirmation is a boolean; there is no approval-request payload or reply endpoint in this callback. |
| Read current token usage for a CLI worker | Status-line JSON; `/context` UI | Payload reports aggregate/current input and output tokens, context-window size and percentages; `/context` shows a breakdown by category. [Status-line docs](https://antigravity.google/docs/cli/statusline/), [context docs](https://antigravity.google/docs/cli/commands/context/) | Status-line payload is the practical machine-readable read surface. Docs do not promise a complete accounting of every billing or quota metric in that payload. `/usage` shows model-credit consumption/quota in the CLI UI. |
| Compact a conversation | `/compact` command | The CLI documents `/compact` (CLI v1.2.15+) to write a checkpoint in the same conversation, and headless mode documents resuming with `--conversation <id>` and prompt input. [Compact docs](https://antigravity.google/docs/commands/compact/), [headless docs](https://antigravity.google/docs/cli/headless/) | Docket can issue a supported CLI command for a CLI-owned session only after validating the exact resume behavior against the installed version. Do not infer a stable remote compact endpoint. ACP exposes CLI-supported slash commands to clients, but the docs do not specifically guarantee `/compact` in ACP; verify before offering that button. |
| Approve/reject work | ACP permission requests; CLI permission policy | ACP clients receive explicit permission requests and let the user allow or deny. CLI permission rules can be configured, and status-line state says only whether a confirmation is pending. [ACP docs](https://antigravity.google/docs/ide/extensions/acp/), [permissions docs](https://antigravity.google/docs/permissions/) | Only ACP-owned requests have a documented request/reply channel usable by Docket. The status callback cannot safely approve or deny a request, and should not be used to automate approval. |
| IDE extension or local API | Google Antigravity IDE extensions and MCP | Google documents extensions for supported IDEs and MCP servers as a way to add tools to Antigravity. [Extensions](https://antigravity.google/docs/ide/extensions/), [MCP](https://antigravity.google/docs/ide/mcp/) | These are extension/MCP host surfaces, not documented APIs for Docket to enumerate, inspect, or control the host IDE's existing sessions. MCP would let Antigravity call Docket tools (opposite direction). |

## Recommended design

For Docket's goal of monitoring sessions already open in the Antigravity CLI, use the **opt-in CLI `statusLine` callback**, not ACP. The reporter consumes the documented stdin JSON, writes a small metadata-only presence file under Docket's application config directory, and leaves Antigravity's built-in status line visible with `stack_with_default: true`. It records only session ID/title, project basename, model, state, context percentage, pending-confirmation boolean, and report time. Reports older than 15 minutes are ignored because the callback is state-change-driven and Google does not document it as a heartbeat. The user must edit `settings.json`; Docket does not install the reporter or change the file automatically.

ACP remains a separate possible integration for starting Docket-managed Antigravity workers. It is out of scope for the existing-session monitor because it does not attach to arbitrary already-open IDE/App/TUI sessions. Approval and compact are also out of scope: status-line confirmation is display-only, and the documented CLI compact command has no documented remote endpoint.

## Not supported by documented evidence

- Enumerating or attaching to arbitrary pre-existing Antigravity IDE/App/CLI sessions from Docket.
- Reading IDE session transcripts or private local databases as an integration contract.
- Approving an existing CLI/IDE request from Docket using the status-line hook.
- Extracting Google credentials, tokens, or calling undocumented authentication/session APIs.

## Source index

- [Google Antigravity ACP integration](https://antigravity.google/docs/ide/extensions/acp/)
- [Google Antigravity CLI status-line customization](https://antigravity.google/docs/cli/statusline/)
- [Google Antigravity CLI headless mode](https://antigravity.google/docs/cli/headless/)
- [Google Antigravity compact command](https://antigravity.google/docs/commands/compact/)
- [Google Antigravity context command](https://antigravity.google/docs/cli/commands/context/)
- [Google Antigravity permissions](https://antigravity.google/docs/permissions/)
- [Google Antigravity IDE extensions](https://antigravity.google/docs/ide/extensions/)
- [Google Antigravity MCP](https://antigravity.google/docs/ide/mcp/)
