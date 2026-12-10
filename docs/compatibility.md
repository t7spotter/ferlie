# Keyboard and terminal compatibility

Ferlie uses terminal mouse reports, bracketed paste, and the alternate screen. Keep your terminal’s real `TERM` value when using SSH. Allocate a terminal if you run the editor directly as a remote command.

```sh
ssh -t user@server ferlie /path/to/file
```

| Input | Behavior |
| --- | --- |
| Click, drag, double-click, triple-click | Place the caret, select text, select a word, or select a logical line |
| Wheel | Scroll the viewport while keeping the caret in place |
| Click or drag the scrollbar | Click the track to jump or drag the thumb to scroll. The caret stays in place. |
| View → Minimap | Toggle the file overview. Click a preview row to scroll to its lines and keep the caret in place. |
| Shift+Arrow | Extend selection |
| Ctrl+Left / Right | Move by word |
| Home / End | Start / end of logical line |
| Ctrl+Home / End | Start / end of document |
| Page Up / Down | Move by a screen |
| Ctrl+O / Ctrl+S / Ctrl+Q | Open / save / quit |
| Ctrl+A / Ctrl+C / Ctrl+X / Ctrl+V | Select all / copy / cut / paste |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+F | Find. Enter goes forward and Shift+Enter goes backward when the terminal distinguishes it. Tab reaches **Previous** in any terminal. |
| Ctrl+H or F4 | Find and replace. Tab moves between fields and **Next**, **Replace**, and **Replace all**. |
| Ctrl+G | Go to a one-based line or `line:column` |
| Ctrl+Page Up / Down | Switch tabs. Click a tab when your terminal uses these keys for its own tabs. |
| macOS Control+1–9 / 0, Linux Alt+1–9 / 0 | Jump to tabs 1–9 or tab 10 with `0` when the terminal forwards the shortcut. |
| F1 / Esc | Help / close a dialog or clear selection |
| F2 | Toggle mouse capture |
| F6 | Open Appearance. Arrow keys move and change values. Tab reaches Apply, Save as default, and Cancel. |
| F10 | Open menus. Left and Right switch menus. Enter runs an action. |

Many terminals reserve keys for the host application. The editor receives only the sequences the terminal sends. In legacy terminals **Ctrl+H** and Backspace can be identical. When the terminal's erase character is ^H, as `stty -a` shows, Ferlie treats Ctrl+H as Backspace. In many terminals Ctrl+Backspace also sends Ctrl+H and opens Find and replace. **F4** and **Edit → Find and replace** are always available through input the terminal supports. **File → Save as** works even without a distinct Ctrl+Shift+S sequence. On some desktops **F10** opens a terminal menu. Use the clickable menu in that case.

Hold your terminal’s native selection modifier, typically **Shift** on Linux, when dragging to bypass mouse capture. The modifier varies with terminal preferences. **F2** disables capture across terminals that send it. Unicode grapheme boundaries come from Unicode segmentation and width tables. Emoji, ambiguous-width characters, and complex scripts can occupy different numbers of cells on different terminals.

## Clipboard

| Session | Copy | Paste |
| --- | --- | --- |
| Local macOS, X11, or a supported Wayland compositor | System clipboard when available, with an editor copy retained | Ctrl+V reads the system clipboard when available |
| Headless or SSH | Editor clipboard, with an optional OSC 52 terminal write request | Ctrl+V uses the editor clipboard. Use the terminal’s own Paste command to send local clipboard text. |
| Native backend fails | Editor clipboard | Editor clipboard or terminal Paste |

The editor clipboard is shared across tabs for the life of the process. After a copy falls back to the editor clipboard, Ctrl+V uses that copy so stale system data does not take precedence. On X11 and some Wayland sessions, clipboard data offered by the editor can disappear when the owning process exits unless a clipboard manager retains it.

To let a remote copy reach the local terminal, set `osc52 = true`. The editor emits a write request when native copy is unavailable and the selection is within the request size limit. The terminal may prompt, accept, or ignore it. The editor reports that it requested the copy and keeps its internal copy. Use terminal-native paste to read the local clipboard over SSH.

tmux can relay application OSC 52 writes when its clipboard policy and outer terminal support them. See the [tmux clipboard guide](https://github.com/tmux/tmux/wiki/Clipboard). Terminal applications sharing that tmux server also gain access to its clipboard write policy.

## Terminal families

| Terminal | Notes |
| --- | --- |
| macOS Terminal | Use **Cmd+V** for terminal-native paste. Function-key behavior depends on macOS keyboard settings. |
| iTerm2 | Use **Cmd+V** for terminal-native paste. Clipboard access depends on iTerm2 preferences. |
| Ghostty | A recognized `TERM=xterm-ghostty` enables enhanced key disambiguation. Terminal key mappings still apply. |
| Windows Terminal | Run the Linux build via SSH or WSL. Use the terminal’s configured Paste shortcut. |
| Common Linux terminals | Ctrl+Shift+V is a common terminal Paste shortcut. Mouse override and word-navigation sequences vary. |
| tmux | Use its configured terminal type and a compatible outer terminal. See its clipboard documentation for OSC 52. |

See the [verification report](verification.md) for the combinations exercised in this workspace.
