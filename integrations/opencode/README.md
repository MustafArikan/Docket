# OpenCode TUI presence

This opt-in plugin was tested with OpenCode 2.4.2 on Linux. It lets Docket show the conversation displayed in each open TUI, including idle conversations. Docket and the TUIs must connect to the same local OpenCode V2 service.

From the Docket repository root on Linux, install the reporter in OpenCode’s user config directory.

```sh
plugin_dir="${XDG_CONFIG_HOME:-$HOME/.config}/opencode/plugins/docket"
mkdir -p "$plugin_dir"
cp integrations/opencode/tui.js "$plugin_dir/tui.js"
```

Restart running OpenCode TUIs after installing. Docket can discover them on its next refresh, including when it starts after the TUI.

The plugin reports the selected session ID and the service identity every two seconds. It removes its report when the TUI exits gracefully. If the TUI is killed, its last report expires after eight seconds. The reporter tracks the selected conversation in each TUI. Background tabs and standalone TUIs on a different service do not appear in Docket.

To restore server activity reporting, close the TUIs, remove the plugin, and remove the reporter’s local state directory.

```sh
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}"
rm -- "$config_dir/opencode/plugins/docket/tui.js"
rm -r -- "$config_dir/docket/opencode-presence"
```
