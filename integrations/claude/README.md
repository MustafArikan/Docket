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
- `rate_limits` appears only after the first API response in a session and only for subscribers. Without it the reporter leaves the last file in place. API-key users get no limit data, and Docket says so.
- The numbers update only when Claude Code refreshes its status line. Docket shows a window whose `resets_at` has passed as stale ("eski"), not as current.

## Remove

Delete the `statusLine` block from `~/.claude/settings.json` and remove `claude-limits.json`.

Reference: [Claude Code status line documentation](https://code.claude.com/docs/en/statusline).
