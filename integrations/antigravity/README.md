# Antigravity CLI session monitor

This opt-in reporter lets Docket show recent sessions from the Antigravity CLI. It uses Google’s documented `statusLine` command callback, which sends one JSON session-state object to stdin whenever agent state changes. It does not attach to Antigravity IDE/App sessions or control CLI sessions.

## Setup

Requirements: Antigravity CLI and Node.js 22 or later. From the Docket repository root, get the reporter’s absolute path:

```sh
node -p "require('node:path').resolve('integrations/antigravity/statusline.mjs')"
```

Open `~/.gemini/antigravity-cli/settings.json` and merge this `statusLine` object into its existing JSON, replacing `/absolute/path/to/docket/integrations/antigravity/statusline.mjs` with the path above:

```json
{
  "statusLine": {
    "type": "command",
  "command": "node \"/absolute/path/to/docket/integrations/antigravity/statusline.mjs\"",
    "enabled": true,
    "stack_with_default": true
  }
}
```

On Windows, use a Windows absolute path and escape its backslashes for JSON. Keep the rest of your settings. `stack_with_default: true` retains Antigravity’s built-in status line. If you already use a custom `statusLine` command, save it first: Antigravity supports one command here, so enabling this reporter replaces that custom command unless you combine them yourself.

Start or resume an Antigravity CLI session. On the next status change, Docket creates `antigravity-presence/` under its application config directory and begins showing reports. No report directory means the hook has not reported yet; an existing directory with no recent reports means no session has reported recently.

## Data and limits

The reporter writes one small JSON file per conversation under the Docket app config directory (`dev.mustafarikan.docket/antigravity-presence`). It keeps only the session ID, title, project basename, model label, agent state, context-window used percentage, the pending-confirmation boolean, and the time reported. It also records the parent `agy` process ID and its start time so Docket can find the session's tmux pane: when agy runs inside tmux and is idle, Docket's "Compact et" types `/compact` and Enter into that pane; otherwise it copies `/compact`. It does not save transcript paths, email addresses, token counts, prompts, credentials, or approval details. Files are written with user-only permissions and atomically replaced.

Docket shows the pending-confirmation flag as read-only status. It cannot approve or reject that request or infer exact billed token use from this callback. Google documents the callback as running when agent state changes, not as a periodic heartbeat; Docket therefore treats reports older than 15 minutes as stale. A long-idle open CLI may disappear until its next state change.

## Weekly limit

If the payload's `quota` object has the documented `gemini-weekly` bucket with `remaining_fraction`, the reporter also writes `docket/antigravity-limits.json` in the user cache directory (`~/.cache` on Linux) with `observed_at` and the weekly `used_percentage` and `resets_at` (from `reset_time`). Google's example shows `remaining_fraction` as a value between 0 and 1. Docket reads that range as documented, but Google does not state it outright. The status line documents no 5-hour window, so Docket shows the 5-hour slot as having no data.

## Approvals in Docket (optional)

`approval.mjs` is a `PreToolUse` hook that shows agy tool calls in Docket's "İzin ver / Reddet" card. Create or merge `~/.gemini/config/hooks.json`:

```json
{
  "docket-approval": {
    "PreToolUse": [
      { "matcher": "*", "hooks": [{ "type": "command", "command": "node /absolute/path/to/approval.mjs", "timeout": 30 }] }
    ]
  }
}
```

It waits at most 20 s. Without a Docket answer (Docket closed, timeout, error, or a safe tool while "Onay: sadece riskli" is on) it prints `{"decision":"ask"}`, which leaves the call to agy's own approval rules. Remove the `docket-approval` key to uninstall.

## Remove

Remove the `statusLine` block from `~/.gemini/antigravity-cli/settings.json` or disable it with `"enabled": false`. Delete the `antigravity-presence` directory under Docket’s app config directory to remove saved reports. No login or credential setup is part of this integration.

References: [Google status-line documentation](https://antigravity.google/docs/cli/statusline/), [Google CLI settings](https://antigravity.google/docs/settings?tab=cli).
