# Ferlie changelog

## Unreleased

- Exit and save recovery drafts when the terminal closes or an SSH connection drops. Previously the editor could keep running in the background and ignore termination requests.
- Check for new releases in the background at most once a day. Startup and shutdown no longer wait for the network, and the Y/N prompt is gone. A footer notice and one line after quitting show `ferlie --update`. Turn the check off with `update_check = false` or `FERLIE_NO_UPDATE_CHECK=1`. A request cut short by a quick exit is retried after an hour. Package-managed copies never check, and `--update` and `--uninstall` refer you to the package manager.
- Keep the caret in place after **Replace all**.
- Highlight extensionless scripts from their shebang or first line.
- Edit long lines that contain non-ASCII text without long pauses. Re-highlight only from the edited line, which also keeps colors correct inside long comments and strings.
- Save after metadata-only changes such as `chmod` or `touch` when the content is unchanged.
- Create new documents with the permissions your umask allows. Recovery drafts, state, and a configuration file created by Ferlie stay private.
- Report and ignore unknown settings instead of discarding the whole configuration file.
- Warn when a file opens in a folder that is not writable.
- Treat Ctrl+H as Backspace when the terminal's erase character is ^H. F4 opens Find and replace.

## 0.5.0

- Drag the wider, two-column scrollbar to navigate long files.
- Toggle **View → Minimap** for a clickable file overview that highlights the visible lines. Set `minimap = true` to enable it at startup.
- Find contribution links and donation addresses in the README.

## 0.4.0

- Stabilize punctuation when repainting lines with mixed right-to-left and left-to-right text.
- Install with a single command. The installer uses Ferlie’s official repository by default and supports `--repo` overrides.
- Check for a newer release at startup and ask before installing it.
- Complete paths in **Open** and **Save as**. Jump to numbered tabs with Control on macOS or Alt on Linux.
- Drag the scrollbar or click its track to move through a long file while keeping the caret in place.

## 0.3.0

- Run `ferlie --update` to update the standalone executable you launched to the latest verified GitHub release. The updater preserves configuration and recovery drafts.
- Click **×** on a tab to close it or **Close** in the footer to quit Ferlie. Both actions prompt before closing files with unsaved changes.

## 0.2.0

- Customize Ferlie from **View → Appearance** or **F6**. Preview themes, accents, and editor layout, then apply the settings for the session or save them as defaults.
- Run `ferlie --uninstall` to remove the standalone installation you launched while preserving configuration and recovery drafts.
- The installer reports download progress, checksum verification, and the destination it installs or updates.

## 0.1.0

- Modeless editing with mouse selection, familiar shortcuts, and tabbed files.
- Grapheme-aware movement and hit testing, UTF-8 with BOM support, and LF/CRLF handling.
- Undo and redo, highlighting, find and replace, and automatic indentation.
- Native and internal clipboard integration, bracketed paste, and optional OSC 52 copy.
- Guarded atomic saves, external change detection, and signal-time draft recovery.
- User-local verified installer and GitHub release builds for Linux and macOS.
