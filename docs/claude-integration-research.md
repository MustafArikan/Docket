# Claude Code integration research

Checked 2026-11-27 against Claude Code 2.1.332 on this machine and Anthropic's current documentation.

## What Docket can read

`claude agents --json` is the supported local session-discovery interface. Anthropic documents it as a JSON array of active sessions, including interactive and background sessions; `--all` adds completed background sessions. It requires no special paid-plan endpoint. Docket already invokes this command and recognizes idle/waiting rows. On this machine it returned `[]`, so no live-session JSON sample was available to inspect. [CLI reference](https://code.claude.com/docs/en/cli-reference)

The installed CLI's `claude agents --help` agrees: `--json` prints active sessions (interactive and background) and `--all` includes completed background sessions. Docket should preserve its current bounded process invocation and parse only documented metadata fields. A foreground process that is busy is discoverable, but it is not safe to assume `agents --json` exposes every terminal's current prompt or a stable complete state model.

## Model and token usage

Claude Code stores local per-project session transcripts under `~/.claude/projects/*/*.jsonl`; Anthropic's monitoring documentation names this path and explicitly says transcript entry format is internal and can change between releases. The persisted assistant response records can provide model, timestamp, and token usage locally, but parsing them is a version-sensitive compatibility path, not a supported public schema. [Monitoring: message/transcript correlation](https://code.claude.com/docs/en/monitoring-usage#event-correlation-attributes)

Anthropic's supported exact usage export is OpenTelemetry. It can report model, request timestamp/duration, token counts (input/output/cache), and cost. However, it must be enabled with environment variables or managed/user settings and configured with an exporter. Docket must not enable or configure it on the user's behalf; therefore it is not a zero-setup source. Raw API body telemetry can include prompts and must not be used. [Monitoring](https://code.claude.com/docs/en/monitoring-usage)

Smallest useful implementation: keep `agents --json` for live/idle process rows and optionally scan local JSONL only for explicitly recognized assistant usage fields. Bound file count and bytes, deserialize only metadata needed for attribution, never serialize transcript text into Docket responses or logs, and mark history incomplete when a record has positive token usage but lacks a usable model. Deduplicate by `message.id`: the Messages API defines it as a unique object identifier, which also protects against duplicated streamed records and copied/forked transcript files. [Messages API response](https://platform.claude.com/docs/en/api/messages/create)

The same bounded metadata scan can fill a live session's model only by exact transcript `sessionId` match; an optional CLI `model` field is accepted only when it is a valid identifier. Do not use an unrelated transcript's newest model as a fallback. `message.id`, `message.model`, usage fields, timestamp, and `sessionId` are read locally but their transcript envelope remains undocumented and may change, so unknown formats must degrade to missing model/partial usage rather than guessed values.

This environment had no local project transcript files, so the on-disk assistant usage shape could not be confirmed from a real session. The code's fixture is therefore synthetic and guarded; it does not establish Anthropic's private transcript envelope as a stable contract. Existing OpenCode and Codex usage readers are separate.

## Controls and limits

Claude Code does support an opt-in permission bridge: a configured `PermissionRequest` hook runs when a tool is about to request permission and can return an explicit `allow` or `deny` decision. It receives `tool_name` and `tool_input` (which may contain a command or other sensitive request data). With no hook decision, an interactive session continues through its ordinary permission flow; in `-p` without a permission host, a request is denied unless something (such as a hook) approves it. A Docket bridge would need a locally installed/configured command hook that sends a narrowly scoped approval request to Docket and waits synchronously for the user's explicit decision. On timeout/error it should return no decision (preserving the normal interactive prompt; `-p` retains its normal auto-deny), never auto-approve. No bridge exists by default, so current Docket cannot approve existing Claude prompts. Installing/configuring such a hook changes user Claude settings and grants Docket influence over tool execution; it must be a separate, deliberate opt-in. [PermissionRequest hook](https://code.claude.com/docs/en/hooks#permissionrequest)

`PermissionDenied` is not a general approval surface: it runs for auto-mode classifier denials, not ordinary permission-dialog denials, and can only tell the model to retry. `PreCompact` runs before manual `/compact` or automatic compaction and may block that operation; it cannot trigger compaction. `PostCompact` only observes completion. Therefore no supported external API was found to initiate compact on an existing local terminal session. [PermissionDenied hook](https://code.claude.com/docs/en/hooks#permissiondenied), [PreCompact hook](https://code.claude.com/docs/en/hooks#precompact)

## Local inspection

- `claude --version`: `2.1.332`
- `claude agents --json`: `[]`
- `~/.claude/projects` and its JSONL transcripts were absent; only installed skills were present under `~/.claude`.
- No installation, login, settings, or telemetry configuration was changed.
