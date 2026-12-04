# Claude Code limits for Docket

Claude Code sends session JSON to its `statusLine` command on stdin. For claude.ai Pro, Max and Ultra subscribers that JSON includes `rate_limits.five_hour` and `rate_limits.seven_day`, each with `used_percentage` (0–100) and `resets_at` (Unix epoch seconds). This reporter saves only those four numbers and the time it saw them. Docket shows them as the remaining 5-hour and weekly limit. No API calls, no credentials.

## Setup

Requirements: Node.js 22 or later. From the Docket repository root, get the reporter's absolute path:

```sh
node -p "require('node:path').resolve('integrations/claude/statusline.mjs')"
```

Merge this into `~/.claude/settings.json`, replacing the path:

```json
{
  "statusLine": {
    "type": "command",
    "command": "node \"/absolute/path/to/docket/integrations/claude/statusline.mjs\""
  }
}
```

The command replaces Claude Code's custom status line, so it also prints a short line, for example `Opus · bağlam %8 · 5s %77 kaldı · hafta %59 kaldı`. If you already use a custom `statusLine`, it is replaced; combine the two yourself if you want both.

## Data and limits

- File: `~/.cache/docket/claude-limits.json` (`$XDG_CACHE_HOME/docket` if set; `~/Library/Caches/docket` on macOS; `%LOCALAPPDATA%\docket` on Windows). Contents: `observed_at`, `five_hour` and `seven_day` with `used_percentage` and `resets_at`. Written atomically with user-only permissions.
- Session context: `dev.mustafarikan.docket/claude-presence/<session_id>.json` under the config directory (`$XDG_CONFIG_HOME` or `~/.config`), holding only `session_id`, `context_window.used_percentage` and the time. Docket shows it as "Bağlam %N" on the matching session row.
- `rate_limits` appears only after the first API response in a session and only for subscribers. Without it the reporter leaves the last file in place. API-key users get no limit data, and Docket says so.
- The numbers update only when Claude Code refreshes its status line. Docket shows a window whose `resets_at` has passed as stale ("eski"), not as current.

## Remove

Delete the `statusLine` block from `~/.claude/settings.json` and remove `claude-limits.json`.

Reference: [Claude Code status line documentation](https://code.claude.com/docs/en/statusline).

# Approvals in Docket ("İzin ver" / "Reddet")

`permission.mjs` is a `PermissionRequest` hook. When Claude Code is about to ask for permission, it writes a request (tool name, a short redacted summary such as the command or file path, cwd, session id) to `~/.config/dev.mustafarikan.docket/approvals/<id>.json` (mode 0600) and waits for Docket's answer. The card shows up under the Claude session, which reads "Onay bekliyor".

It never allows on its own. It prints nothing, so Claude Code shows its own prompt, when:

- Docket is not running (its `docket.alive` heartbeat is older than 10 seconds): the hook exits at once;
- no answer arrives within `DOCKET_APPROVAL_TIMEOUT` seconds (default 120);
- the answer is malformed, or anything fails.

`AskUserQuestion` and `ExitPlanMode` always use Claude Code's own prompt. Request and answer files are removed when the hook exits.

Merge into the `hooks` block of `~/.claude/settings.json`, replacing the path. The hook `timeout` (seconds) must stay above the script's wait:

```json
{
  "hooks": {
    "PermissionRequest": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "node \"/absolute/path/to/docket/integrations/claude/permission.mjs\"",
            "timeout": 150
          }
        ]
      }
    ]
  }
}
```

Other hook-based agents can reuse `integrations/approvals.mjs` (`requestApproval({provider, session_id, cwd, tool_name, summary})`); Docket accepts `claude`, `cursor`, `antigravity` and `grok`. Remove: delete the `PermissionRequest` entry.

Reference: [Claude Code hooks, PermissionRequest](https://code.claude.com/docs/en/hooks#permissionrequest).
