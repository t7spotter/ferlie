# Ferlie changelog

## 0.6.0

- Keep your unsaved work when the terminal closes or an SSH connection drops. Ferlie now exits and saves a recovery draft instead of running on in the background.
- Open Ferlie without waiting for the network. The update check runs in the background at most once a day and stays silent offline. When a release is available, the footer mentions it and one line after you quit shows `ferlie --update`. The Y/N prompt is gone. Turn the check off with `update_check = false` or `FERLIE_NO_UPDATE_CHECK=1`. Copies installed by a package manager leave updates to it.
- Save safely after `chmod`, `touch`, or other metadata-only changes, and get a warning instead of overwriting a same-size change made by another program.
- Edit long lines, minified files, and large source files with much less delay. Syntax colors stay correct inside long comments and strings while you type.
- Open large files faster. The download is about 12 percent smaller.
- Keep the caret in place after **Replace all**.
- Get syntax colors for extensionless scripts from their shebang line.
- Use Backspace in terminals that send Ctrl+H for it. **F4** still opens Find and replace.
- See a warning when a file opens in a folder that is not writable. Use **File → Save as** to keep your changes.
- Create new documents with your usual permissions. Ferlie's own settings, state, and recovery drafts stay private.
- Keep your settings when the configuration file contains an option this version does not know. Ferlie names it and ignores it.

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
