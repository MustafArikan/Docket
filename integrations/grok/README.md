# Grok CLI for Docket

Docket lists open Grok CLI sessions from `~/.grok/active_sessions.json` and reads the plan limit from `grok usage --json`. Neither needs setup. The two scripts here are optional and need Node.js 22 or later. Replace `/absolute/path/to/docket` with the path of your clone.

## Context and working state

`statusline.mjs` reports the session ID, model label, context percentage and whether a turn is running. Add to `~/.grok/config.toml`:

```toml
[ui.status_line]
type = "command"
command = "node /absolute/path/to/docket/integrations/grok/statusline.mjs"
```

It replaces Grok's status row, so it prints the same default items: directory, model, context. Reports are written to `dev.mustafarikan.docket/grok-presence/` in the platform config directory with user-only permissions.

## Approvals

`approval.mjs` is a `PreToolUse` hook. Create `~/.grok/hooks/docket.json`:

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "node",
            "args": ["/absolute/path/to/docket/integrations/grok/approval.mjs"],
            "timeout": 60
          }
        ]
      }
    ]
  }
}
```

A Grok hook can block a tool call but cannot approve one. Docket therefore offers **Decline** and **Continue**; Continue hands the call back to Grok's own permission flow. The same happens when Docket is closed, after 45 seconds without an answer, and on any error.

## Remove

Delete `~/.grok/hooks/docket.json` and the `[ui.status_line]` block.
