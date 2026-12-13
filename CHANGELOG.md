# Ferlie changelog

## Unreleased

- Browse a project without leaving the editor. `ferlie .`, or `ferlie PATH` with a folder, opens a **Files** tree. Click a folder to open or close it and a file to edit it. Folders are read only when you expand them, each listing stops at 4,096 entries, and changes made by other programs appear on their own. Dotfiles are shown. **Folder…** switches projects, and the **…** menu has **Refresh** and **Hide dotfiles**. **Ctrl+B** shows or hides the tree, and **File → Open folder…** does the same job as **Folder…**.
- Read two files side by side. Drag a tab toward the left or right edge to split the editor, along a tab strip to reorder, or onto the other editor to move it. Each side keeps its own tabs, and each file keeps its caret, scroll position, and undo history. **View** has the same actions for the keyboard and for terminals without mouse reports: **Move tab to right split**, **Move tab to other group**, **Focus other group**, **Join groups**, and **Move tab left** and **right**. Opening a file that is already open jumps to its tab with your unsaved edits.
- Run commands in a real shell below your code. **Ctrl+J**, or **Terminal** in the header, opens an interactive shell in the project folder. Keep editing while a command runs. **Hide** keeps the shell and its job running. **New** starts up to four shells, and **End**, **Copy**, and **Paste** manage them. Full-screen programs, colors, the mouse, bracketed paste, and 2,000 lines of scrollback work. Every key except **Ctrl+B**, **Ctrl+J**, and **F10** goes to the shell, and **F10** then **Enter** returns to the editor. Quitting asks before ending running shells.
- Keep the shell tidy when things go wrong. Closing the terminal or dropping an SSH connection stops each shell and its foreground job, and still writes recovery drafts for unsaved files. A failed shell start leaves the editor as it was.
- Fit small windows. Without room for two editors, the tree, and a terminal, the focused panel fills the work area and your layout returns when the window grows. Drag the **Files** or **Terminal** title or its divider to resize, and use the panel scrollbars.
- Keep tab buttons where they are. Every tab reserves room for its unsaved marker, so editing never moves a **×** under your pointer. Switching tabs keeps each file's own scroll position instead of jumping back to the caret.
- Start as lightly as before. With both panels closed there is no directory reader and no shell process, and startup and typing match 0.8.2 within run-to-run noise. The static Linux x86_64 binary grows by about 270 KiB and first-frame memory by about 0.3 MiB.
- Know that **Ctrl+B** and **Ctrl+J** now belong to Ferlie. Inside tmux, whose prefix is also Ctrl+B, press it twice or use the **Files** button.
- Fix the shell menu cutting off its labels, and a folder showing an error when a file vanished while it was being listed. Guest shells also start on macOS libcs that reject `O_CLOEXEC` in `posix_openpt`.

## 0.8.2

- Update and uninstall a standalone copy from any folder, including `/opt/homebrew/bin`, `~/.cargo/bin`, and a Python virtual environment's `bin`. Ferlie now treats a copy as managed only when the package manager's own records say so: Homebrew's Cellar, Cargo's install list, or pip's install record. If an earlier version refuses to update such a copy, run the installer again once.

## 0.8.1

- Leave mise installs to mise even when `MISE_DATA_DIR` points somewhere else.

## 0.8.0

- Install Ferlie with your package manager: Homebrew (`brew install t7spotter/ferlie/ferlie`), `cargo binstall ferlie`, `pipx install ferlie`, `uv tool install ferlie`, `uvx ferlie`, and mise. Each installs the same prebuilt native binary, and each package manager handles updates and removal.
- Leave updates to mise, pip, pipx, and uv. Copies they install no longer check for updates, and `ferlie --update` names the package manager that owns the copy.

## 0.7.0

- See what happened at a glance. Footer messages are colored by meaning, with ✓ for success and ! for problems, at any terminal width.
- Tell the current search match from the others in every accent. Find shows "3 of 41" and says when it wraps.
- Use dialogs that share one layout. Tool panels rest on the footer, dialogs stay below the header, the default button is no longer drawn as focused, and confirmation buttons never truncate.
- Open menus under their own title, which stays highlighted. View settings show check marks and the menu stays open while you toggle them.
- Read the active line, comments, and dialogs in more terminals. 16-color and monochrome terminals get dialog borders and colors that work on light and dark backgrounds.
- Keep File, Save, and Quit as the terminal narrows. Below 24 × 6, the footer asks for a larger window. The 3-row mascot needs 24 rows; shorter terminals show a one-row mascot.
- See the file's folder in the title, tabs sized to their names, ‹ and › on lines that continue off screen, grouped Help in two columns on wide terminals, and a hint on first launch.
- The footer calls Ctrl+Q **Quit**, and the quit confirmation names the files with unsaved changes.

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
