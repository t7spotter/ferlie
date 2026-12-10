# Configuration

Ferlie starts with defaults and reads one optional TOML file.

| Platform | Default path |
| --- | --- |
| Linux | `~/.config/ferlie/config.toml` |
| macOS | `~/Library/Application Support/ferlie/config.toml` |
| Either platform with an absolute `XDG_CONFIG_HOME` | `$XDG_CONFIG_HOME/ferlie/config.toml` |

This file shows all defaults.

```toml
theme = "dark"        # dark, light, mono
accent = "teal"       # teal, blue, violet, amber, rose
tab_size = 4         # 1–16
line_numbers = true
word_wrap = true
highlight_line = true
mascot = true
minimap = false
auto_indent = true
mouse = true
syntax = true
spaces = false       # insert spaces when Tab is pressed
osc52 = false        # allow terminal clipboard copy requests
update_check = true  # check GitHub for a new release at most once a day
```

Open **View → Appearance** or press **F6** to preview the theme, accent, line numbers, word wrap, syntax colors, active-line highlight, and mascot. Click a setting to change it, or use **Up** and **Down** to move and **Left** and **Right** to change the value. **Tab** moves through settings and actions. **Apply** uses the choices for this session. **Save as default** also writes them to the TOML file, preserving comments and other preferences. **Esc** or **Cancel** discards the preview. The individual **View** toggles apply to the current session.

An invalid file produces a status message and the editor opens with defaults. Unknown settings, such as those added by a newer version, are named in a status message and ignored. An out-of-range tab size uses four cells. `NO_COLOR` or `TERM=dumb` makes the editor and preview monochrome while preserving the saved theme. Syntax and accent colors appear with color themes. The mascot switches to a compact header in narrow or short terminals.

Toggle **View → Minimap** for the current session or set `minimap = true` to enable it at startup. The minimap hides automatically when the terminal is too narrow or short.

Existing tabs, line endings, and indentation bytes are preserved when you open a file. **Tab** inserts a tab or enough spaces to reach the next tab stop. **Enter** copies leading indentation and uses the first newline style present in the file. Plain native paste keeps pasted indentation and normalizes line endings to that style. Existing mixed LF and CRLF separators are preserved.

`update_check = false` turns off the background release check. `FERLIE_NO_UPDATE_CHECK=1` does the same from the environment. Packagers can build with `FERLIE_NO_UPDATE_CHECK=1` set to remove the check from the executable. The last check time and newest release are stored in `update-check` in the state directory described below. A request cut short because the editor closed is retried after an hour rather than on every launch. Ferlie ignores a damaged or unwritable state file and checks again later.

Recovery drafts use `$XDG_STATE_HOME/ferlie/recovery` when `XDG_STATE_HOME` is absolute. Defaults are `~/.local/state/ferlie/recovery` on Linux and `~/Library/Application Support/ferlie/recovery` on macOS. Drafts are created with user-only permissions after a catchable abnormal exit or a closed terminal. Folders and a new `config.toml` that Ferlie creates for itself are also private to the user. Documents you create follow your umask. The exit message identifies each saved draft.

If you used the Jotni preview, copy its `config.toml` from the old `jotni` directory to the corresponding `ferlie` directory. Earlier recovery drafts are available under `jotni/recovery` in the same state location.
