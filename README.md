# Docket

**One small desktop panel for all your coding agents.** See how much of each plan is left, which sessions are running, how full their context is, and answer permission requests without hunting for the right terminal.

Docket works with Codex, Claude Code, Cursor, Antigravity CLI, OpenCode and Grok CLI. It runs locally on Linux, Windows and macOS, and is built with Tauri 2, Rust and plain HTML/CSS/JS.

<p align="center">
  <img src="docs/panel-dark.png" width="380" alt="Docket panel, dark theme, with sample data: remaining limits per agent, a token chart, sessions and pending decisions">
  <img src="docs/panel-light.png" width="380" alt="The same panel in the light theme">
</p>

<p align="center"><sub>Demo view with sample data. The desktop app shows approvals under the session they belong to.</sub></p>

## What it does

- **Remaining limits.** 5-hour, weekly or plan-period limits for every agent installed on your machine, with reset times.
- **Token activity.** Hourly token use over the last 24 hours, in total or per model.
- **Live sessions.** Open sessions across agents, with project, model, state and context use.
- **Approvals.** Allow or decline commands and tool calls from the panel.
- **Compact.** Shrink a session's context once it passes 50%.

Docket does not guess. If an agent does not publish a number, the panel says so instead of showing zero, and a reading from before the last reset is marked as stale.

## Supported agents

| Agent | Sessions | Context | Limits | Approvals | Compact |
|---|---|---|---|---|---|
| Codex | yes | yes | 5-hour + weekly, or 30-day on the free plan | yes | yes |
| Claude Code | yes | with setup | 5-hour + weekly, with setup | with setup | tmux or copy |
| OpenCode | yes | not yet | Zen free tier: when it is hit and when it reopens | yes | yes |
| Cursor | with setup | no | not exposed by Cursor | shell and MCP, with setup | no |
| Antigravity CLI | with setup | with setup | weekly | with setup | tmux or copy |
| Grok CLI | yes | with setup | one plan period | decline only, with setup | tmux or copy |

- **With setup** means adding a small hook or status-line script to that agent's own config. See [Connect your agents](#connect-your-agents).
- **tmux or copy**: if the session runs in tmux and is idle, Docket types `/compact` into its pane. If you have an unsent draft there, `/compact` is added to the end of it. Outside tmux, Docket copies the command for you to paste.
- Live Codex sessions need a running Codex App Server and its local socket, so they are available on Linux and macOS only.

## Install

Download a package from the [latest release](https://github.com/MustafArikan/Docket/releases/latest).

| System | Package | Install |
|---|---|---|
| Fedora | `.rpm` | `sudo dnf install ./Docket-*.rpm` |
| Ubuntu 24.04+, Debian 13+ | `.deb` | `sudo apt install ./Docket_*.deb` |
| Other Linux (x86_64) | `.AppImage` | `chmod +x Docket_*.AppImage`, then run it |
| Windows 11 (x64) | `-setup.exe` | run the installer |
| macOS (Apple silicon) | `.dmg` | open it and drag Docket to Applications |

The packages are not code-signed, so Windows SmartScreen and macOS Gatekeeper will warn you on first launch. If you would rather not bypass that, [build from source](#build-from-source).

If the AppImage cannot start because of FUSE, run it with `--appimage-extract-and-run`.

### Platform status

Docket is used day to day on Fedora with the `.rpm`. CI runs the tests on Ubuntu, Windows and macOS, then installs the `.deb`, the Windows installer and the `.dmg` and checks that the panel starts. Beyond that, the current version has had little hands-on testing there. Bug reports are welcome.

### Start at login

Run Docket with `--hidden` to start it without opening the panel. Limits and approvals still work in the background. On Linux, save this as `~/.config/autostart/docket.desktop`:

```ini
[Desktop Entry]
Type=Application
Name=Docket
Exec=docket --hidden
```

## Connect your agents

Codex and OpenCode need no scripts for limits, usage and approvals. For the rest, clone this repository somewhere permanent, install Node.js 22 or later, and follow the guide for each agent you use:

- [Claude Code](integrations/claude/README.md): limits, context, approvals
- [Cursor](integrations/cursor/README.md): sessions, token use, approvals
- [Antigravity CLI](integrations/antigravity/README.md): sessions, context, approvals
- [Grok CLI](integrations/grok/README.md): context, approvals
- [OpenCode](integrations/opencode/README.md): optional plugin that also lists idle sessions

### How approvals work

1. The agent's hook writes the request to a file only you can read, and waits.
2. The panel shows it under the matching session.
3. Your answer goes back to the hook, and the agent carries on.

**Nothing is ever approved automatically.** If Docket is closed, you do not answer in time, or something fails, the hook makes no decision and the agent falls back to its own permission flow. Turn on **Approvals: risky only** in Settings to be asked only about commands, file changes and MCP calls.

The Cursor hook makes Cursor ask for every shell and MCP call while Docket is closed, because Cursor treats an empty hook reply as approval.

## Privacy

- No account, no telemetry and no Docket server.
- Docket does not store credentials. It reads local files and calls the agents' own commands and local services. Those commands may contact their provider, for example to read your quota.
- Prompts and transcripts are never copied. Usage logs are read only for token counts, model names and timestamps.
- Approval requests hold a short summary with recognizable secrets masked, and are deleted once answered.

Docket keeps its settings and session reports in `dev.mustafarikan.docket` in your config directory. Its last known limits and usage are in `docket` in your cache directory. On Linux those are `~/.config` and `~/.cache`. Other local tools can read the panel's numbers from `~/.cache/docket/usage.json`.

## Using the panel

- **Pin** keeps the panel open and locks its position. Unpinned, it hides when you switch to another app; on Wayland, hide it with Escape.
- **Escape** or closing the window hides the panel. **Quit** is in Settings and in the tray menu.
- To reopen it, use the tray icon or launch Docket again. This also works on desktops without a tray, such as stock GNOME.
- Settings has three palettes, a light theme and an opaque panel. **Always on top** works on Windows; on GNOME, right-click the Docket header and choose it from the window menu.

## Build from source

You need Node.js 22+, stable Rust and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
git clone https://github.com/MustafArikan/Docket.git
cd Docket
npm ci
npm run tauri dev
```

To build a package, choose the bundle for your system: `deb`, `rpm`, `appimage`, `nsis` or `dmg`.

```sh
npm run tauri build -- --bundles rpm
```

### Tests

```sh
npm test                                              # hooks and window logic
npm run verify                                        # the panel in a real Chromium
cargo test --manifest-path src-tauri/Cargo.toml       # Rust
```

`verify` finds Chrome or Edge on its own; set `CHROME_PATH` to use another browser. None of the tests need an account.

### Layout

| Path | Contents |
|---|---|
| `ui/` | The panel. No framework and no build step |
| `src-tauri/src/` | Window, tray, limits, usage history and one adapter per agent |
| `integrations/` | Hook and status-line scripts that run inside the agents |
| `tests/`, `verify.mjs` | Node tests and the browser check |

[PRODUCT.md](PRODUCT.md) describes the product rules behind the panel.

## License

[MIT](LICENSE) © Mustafa Arıkan

Docket is an independent project and is not affiliated with the makers of the agents it supports.
