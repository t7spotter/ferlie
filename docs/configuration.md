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
tab_size = 4         # 1–16
line_numbers = true
word_wrap = true
auto_indent = true
mouse = true
syntax = true
spaces = false       # insert spaces when Tab is pressed
osc52 = false        # allow terminal clipboard copy requests
```

The **View** menu changes options for the current session. Add the preference to the TOML file to use it on your next launch. An invalid file produces a status message and the editor opens with defaults. An out-of-range tab size uses four cells. A `NO_COLOR` environment variable selects the monochrome theme at launch.

Existing tabs, line endings, and indentation bytes are preserved when you open a file. **Tab** inserts a tab or enough spaces to reach the next tab stop. **Enter** copies leading indentation and uses the first newline style present in the file. Plain native paste keeps pasted indentation and normalizes line endings to that style. Existing mixed LF and CRLF separators are preserved.

Recovery drafts use `$XDG_STATE_HOME/ferlie/recovery` when `XDG_STATE_HOME` is absolute. Defaults are `~/.local/state/ferlie/recovery` on Linux and `~/Library/Application Support/ferlie/recovery` on macOS. Drafts are created with user-only permissions after a catchable abnormal exit. The exit message identifies each saved draft.

If you used the Jotni preview, copy its `config.toml` from the old `jotni` directory to the corresponding `ferlie` directory. Earlier recovery drafts are available under `jotni/recovery` in the same state location.
