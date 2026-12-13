<div align="center">

<img src="docs/media/ferlie-mascot.svg" alt="" width="120">

# Ferlie

**Terminal editing, without the learning curve.**

A modern, lightweight, mouse-friendly terminal text editor for Linux and macOS, written in Rust.<br>
Click, drag, copy, paste, undo. It works the way you already expect, locally and over SSH.<br>
When you want more, open a folder tree, split two files side by side, and run a shell in a panel.

[![Release](https://img.shields.io/github/v/release/t7spotter/ferlie?color=2faeb0)](https://github.com/t7spotter/ferlie/releases)
[![Checks](https://github.com/t7spotter/ferlie/actions/workflows/ci.yml/badge.svg)](https://github.com/t7spotter/ferlie/actions/workflows/ci.yml)
[![MIT license](https://img.shields.io/badge/license-MIT-2faeb0)](LICENSE)

[Install](#install) · [See it work](#see-it-work) · [Workspace](#work-in-a-folder-side-by-side) · [Compare](#how-ferlie-compares) · [Shortcuts](#essential-shortcuts) · [Docs](#documentation)

<img src="docs/media/hero.gif" alt="Ferlie in a terminal: launching with ferlie dot, clicking a file in the folder tree, double-clicking a word and typing, dragging a tab to split the editor, running a command in the shell panel while typing in the other editor, and saving both files" width="860">

</div>

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh | sh
```

Then open a file:

```sh
ferlie server.toml
```

Ferlie is one standalone binary. The installer picks the right build for Linux or macOS on Intel or ARM64, verifies its SHA-256 checksum, and puts it in `~/.local/bin`. No root, no runtime, no package manager. Make sure that folder is on your `PATH`. [More ways to install](#more-ways-to-install)

## Why Ferlie

Most terminal edits are small. Open a config file, change a line, save, get out. Nano and Vim are excellent tools, and both can do far more than that. But a quick edit shouldn't begin with remembering how to save, or which mode you are in. If you are looking for a beginner-friendly alternative to Nano or Vim that still feels at home over SSH, Ferlie is built for that.

Ferlie keeps the editing you already know from every other app and puts it in the terminal:

- **The mouse works out of the box.** Click to place the caret, drag to select, double-click a word, triple-click a line. No flag, no config file.
- **The keys you already know.** Ctrl+S saves. Ctrl+C, Ctrl+X, and Ctrl+V copy, cut, and paste. Ctrl+Z and Ctrl+Y undo and redo. Ctrl+Q quits.
- **No modes.** What you type is what appears.
- **Easy to discover.** The footer shows the essentials, the File, Edit, View, and Help menus are clickable, and F1 lists everything else.
- **Room to grow, only when you ask.** `ferlie .` shows the folder as a tree. Drag a tab to an edge to read two files side by side. **Ctrl+J** opens a shell right below your code. All of it is closed by default, so `ferlie notes.txt` starts as lightly as it always did.
- **Careful with your files.** Saves are atomic and check for outside changes first. If the terminal closes, your unsaved work is written to a recovery draft.

## See it work

Every animation here is a recording of the real editor, not a mock-up. Only the pointer, the click rings, and the captions are drawn on afterward. [How they are made](docs/media/README.md)

### Point, click, type

<img src="docs/media/mouse.gif" alt="Clicking to place the caret, double-clicking a word and typing to replace it, triple-clicking a line, deleting it, undoing, then dragging to select, copying, and pasting" width="860">

Click to place the caret. Double-click selects a word and triple-click selects a line. Drag across anything else. Type over a selection to replace it. The wheel and the scrollbar work, and **View → Minimap** gives long files a clickable overview.

### Many files, one window

<img src="docs/media/files.gif" alt="Opening files with live path suggestions, switching between tabs by clicking, closing a tab, and saving a copy with path completion" width="860">

Every file opens in its own tab. Click a tab to switch, click **×** to close it, or press **Ctrl+Page Up** and **Ctrl+Page Down**. A **●** on a tab means unsaved changes, and the tab keeps its size so the **×** never moves under your pointer. In **Open** and **Save as**, matching files and folders appear as you type. Use **Up** and **Down**, **Tab**, or a click to complete a path. Type `~/` to start at your home folder or `/` to browse from the root.

### Work in a folder, side by side

<img src="docs/media/workspace.gif" alt="Launching ferlie dot, expanding a folder in the tree, opening two files, dragging a tab to the right edge until a split marker appears, typing in both editors, dragging the divider to resize them, and hiding the tree with Ctrl+B" width="860">

Run `ferlie .`, or `ferlie path/to/project`, to open a folder. The **Files** tree on the left loads a folder only when you expand it, so a big project costs nothing until you look inside. Click a folder to open or close it and a file to edit it. Changes made by other programs show up in the tree on their own. Dotfiles are visible by default. The tree also has **Folder…** to switch projects and a **…** menu with **Refresh** and **Hide dotfiles**.

| Do this | Result |
| --- | --- |
| Drag a tab toward the left or right edge of the editor | A marker previews the split. Release to place the tab there |
| Drag a tab along its strip | Reorder tabs |
| Drop a tab on the other editor | Move it across. An empty side closes by itself |
| Click inside either editor | Type there. Each file keeps its own caret, scroll position, and undo history |
| Drag a divider, or the **Files** or **Terminal** title | Resize the panel |
| **Ctrl+B** | Show or hide the tree |

There are at most two editors side by side, and one file is never open twice: opening a file that is already open jumps to it with your unsaved edits intact. If you prefer menus, or mouse capture is off, **View** has **Move tab to right split**, **Focus other group**, **Join groups**, and the other equivalents.

### A shell without leaving the editor

<img src="docs/media/terminal.gif" alt="Opening the shell panel with Ctrl+J, running a script, clicking back into the editor and changing two settings while the script prints its progress, saving, hiding the panel, opening it again, starting a second shell, and switching back to the first shell and its output" width="860">

Press **Ctrl+J**, or click **Terminal**, to open a real interactive shell in your project folder. Type your usual command. Click back into the editor while it runs, then come back to read the result. **Hide** puts the panel away and the shell keeps going, so a server can run while you edit. **New** starts another shell, up to four, and the shell's name in the panel switches between them. **End** stops one after you confirm.

Everything you type goes to the shell, including **Ctrl+C**, **Ctrl+D**, and **Ctrl+S**. Ferlie keeps only **Ctrl+B**, **Ctrl+J**, and **F10**, so press **F10** then **Enter** to return to the editor by keyboard. Full-screen programs run in the panel, and a program that asks for mouse reports receives them. In an ordinary prompt, scroll the wheel to read earlier output, drag to select text, and use **Copy** and **Paste** in the panel. The shell runs on the machine that runs Ferlie, so over SSH it is the remote shell. Closing the terminal or losing the connection stops the shells Ferlie started and still saves recovery drafts of unsaved files.

In a short or narrow window, a focused panel takes the whole work area instead of squeezing the editor. Your layout comes back when the window grows. [Keyboard and terminal guide](docs/compatibility.md) · [Workspace design](docs/workspace-design.md)

### Find and replace

<img src="docs/media/find.gif" alt="Searching with every match highlighted and counted, jumping between matches, replacing all with one click, and undoing the replacement with a single Ctrl+Z" width="860">

**Ctrl+F** highlights every match while you type and tells you where you are, like "2 of 3". **Enter** jumps to the next one. **F4** opens find and replace, where you can replace matches one by one or all at once. A single **Ctrl+Z** undoes a Replace all.

### Make it yours

<img src="docs/media/look.gif" alt="Previewing the dark, light, and monochrome themes and several accent colors in the Appearance dialog, applying a light theme, then resizing the terminal as the layout adapts" width="860">

Press **F6** to open Appearance and preview changes before you apply them. Choose a dark, light, or monochrome theme and one of five accent colors, and toggle line numbers, word wrap, syntax colors, the active-line highlight, and the mascot. **Save as default** keeps your choice. The layout follows the size of your terminal, from a wide window to a small tmux pane.

## Small, quick, careful

- **Written in Rust.** One standalone binary. The Linux x86_64 release is about 4.8 MB, including the folder tree and the terminal.
- **Fast to start.** About 7 ms to the first frame for a plain text file, and about 90 ms for a small source file with syntax highlighting. A 50 MiB file opens in about 170 to 190 ms.
- **Light on resources.** About 3 MiB of memory at the first frame for a small file, and no measurable CPU use while idle.
- **Responsive.** A keystroke takes about 0.7 ms to appear in a small file and about 2 ms at the end of a 50 MiB file.
- **Panels cost nothing until you open them.** With the tree and the terminal closed there is no directory worker and no shell process. With a shell printing nonstop output, a typed character still reaches the editor in under a millisecond at the median. A folder with 5,000 entries shows its first rows in about 19 ms, and the listing stops at 4,096 entries per folder.
- **Never waits for the network.** A standalone install checks GitHub for a new release in the background, at most once a day. It never delays opening or closing the editor and stays silent when you are offline. Turn it off with `update_check = false` or `FERLIE_NO_UPDATE_CHECK=1`.
- **Safe saves.** Ferlie writes to a private temporary file in the same folder and replaces the original atomically. It keeps permissions, ownership, and extended attributes where it can. Before replacing a file, it compares it byte for byte with the text it last read or wrote, so a change made by another program is never overwritten silently. If the file changed, **Save as** keeps your draft in a separate file.
- **Recovery for unsaved work.** If your terminal closes, your SSH connection drops, or Ferlie receives a termination signal, it exits and writes a private draft for every tab with unsaved changes. It tells you where the drafts are. This is not autosave: a `kill -9` or a power failure cannot be caught.
- **Conservative with unusual files.** Hard-linked files open read-only, and special files, invalid UTF-8, and binary data are rejected instead of being risked. The tree marks symbolic links and does not follow a linked folder, so a loop cannot trap it.

These numbers come from `tests/benchmark.py` run against a static musl release build, the kind the installer downloads, on a 4-vCPU Xeon Gold 6230R virtual machine, with both panels closed. The panel figures come from a separate glibc build. Built the same way and run side by side on the same day, the 0.8.2 source from before the workspace changes was indistinguishable from the workspace build within run-to-run noise. The workspace build is about 270 KiB larger and uses about 0.3 MiB more memory at the first frame. Your hardware will differ. The [verification report](docs/verification.md) has the full table and the method.

## How Ferlie compares

Nano and Vim are excellent, available almost everywhere, and far more configurable than Ferlie. This table is about what each editor does **out of the box**, before you edit a config file. It uses Nano 7.2 and Vim 9.1 as the reference. Both can be configured to do more than their defaults show.

| | Ferlie | Nano | Vim |
| --- | --- | --- | --- |
| **Editing model** | Modeless | Modeless | Modal |
| **Everyday keys** | Ctrl+S, C, X, V, Z, Y | Ctrl+S, plus its own keys for the rest | `:w`, `y`, `p`, `u`. `mswin.vim` adds Ctrl keys |
| **Mouse** | On by default | `set mouse` | `'mouse'`. Depends on build |
| **Menus** | Clickable, or F10 | Clickable shortcut bar with mouse on | Menu bar in gVim only |
| **Multiple files** | Tabs and two side-by-side editor groups | Buffers, Alt+< and Alt+>. No tab bar | Tab pages and splits. Clickable with mouse on |
| **Folder tree and shell** | Built-in panels, closed until you open them | A file browser inside Open. No shell panel | netrw for the tree, `:terminal` for a shell |
| **Path completion** | Live suggestion list | Tab completion and a file browser | Tab completion. `wildmenu` is on |
| **Learning curve** | Minutes | Short | Steep, then powerful |
| **After a crash or closed terminal** | Recovery drafts | Emergency `.save` files | Swap files, which also survive a kill |
| **Availability** | One-line install | Often preinstalled | Often preinstalled |

Pick Vim when you want modal speed, macros, plugins, and an ecosystem that lasts a career. Pick Nano when you want a tiny editor that is probably already installed. Pick Ferlie when you want to click, select, and type like you do everywhere else, with nothing to configure first. Ferlie has no plugins or macros, shows at most two editors side by side, and is a younger project than either.

## More ways to install

**Use a package manager.** Every option installs the same prebuilt native binary, so nothing compiles and no Python or Node runtime runs. Your package manager handles updates and removal.

| Package manager | Install | Update | Remove |
| --- | --- | --- | --- |
| [Homebrew](https://github.com/t7spotter/homebrew-ferlie) (macOS, Linux) | `brew install t7spotter/ferlie/ferlie` | `brew upgrade ferlie` | `brew uninstall ferlie` |
| [Cargo](https://crates.io/crates/ferlie) with [cargo-binstall](https://github.com/cargo-bins/cargo-binstall) | `cargo binstall ferlie` | `cargo binstall ferlie` | `cargo uninstall ferlie` |
| [pipx](https://pypi.org/project/ferlie/) | `pipx install ferlie` | `pipx upgrade ferlie` | `pipx uninstall ferlie` |
| [uv](https://pypi.org/project/ferlie/) | `uv tool install ferlie` | `uv tool upgrade ferlie` | `uv tool uninstall ferlie` |
| pip | `pip install --user ferlie` | `pip install --user --upgrade ferlie` | `pip uninstall ferlie` |
| [mise](https://mise.jdx.dev) | `mise use -g 'github:t7spotter/ferlie[bin=ferlie]'` | `mise upgrade` | `mise uninstall` |

Try Ferlie without installing it: `uvx ferlie`. Ferlie ships for Linux and macOS on x86_64 and ARM64. With mise, keep the `[bin=ferlie]` part, because the release files are named by platform.

**Pin a version.** Download the installer, read it, and name the release you want.

```sh
curl -fsSLo install.sh https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh
less install.sh
sh install.sh --version v0.8.1
```

Pass `--bin-dir /your/bin` to choose another folder, or `--repo OWNER/REPO` to install from a fork.

**Build from source.** You need Rust 1.88 or newer.

```sh
cargo install --locked ferlie
```

**Update and uninstall.** Run `ferlie --update` to move a standalone install to the latest release. Ferlie verifies the download before replacing itself and keeps your config and recovery drafts. `ferlie --uninstall` removes the executable you launched and leaves your config and drafts alone. Both work over SSH. For a Cargo-managed install, rerun the Cargo install command with `--force` to update and use `cargo uninstall ferlie` to remove it. Ferlie 0.1.0 predates `--uninstall`. Use the installer's `--uninstall` option for it. Copies managed by Homebrew, Cargo, mise, pip, pipx, uv, Nix, Snap, or a system package manager never check for updates, and the commands name the right package manager instead. Run `ferlie --version` to see what you have. Installs older than 0.3.0 have no `--update`. Rerun the installer to upgrade them.

## Essential shortcuts

| Action | Shortcut |
| --- | --- |
| Save, open, quit | Ctrl+S, Ctrl+O, Ctrl+Q |
| Select all, extend the selection | Ctrl+A, Shift+Arrow |
| Copy, cut, paste | Ctrl+C, Ctrl+X, Ctrl+V |
| Undo, redo | Ctrl+Z, Ctrl+Y |
| Find, find and replace, go to line | Ctrl+F, F4, Ctrl+G |
| Move by word, to the line start or end | Ctrl+Left or Right, Home or End |
| Next or previous tab in a group | Ctrl+Page Down or Page Up |
| Show or hide Files / Terminal | Ctrl+B / Ctrl+J |
| Split, reorder, or move a tab | Drag its label, or use View |
| Leave the shell for the editor | F10, then Enter |
| Menus | F10, or click File, Edit, View, Help |
| Appearance | F6 |
| Help | F1 |
| Mouse capture off, for your terminal's own selection | F2 |

Open a file at a line and column with `ferlie +24:8 server.toml`, open several at once with `ferlie first.txt second.txt`, or open a whole folder with `ferlie .`. Open a path that does not exist and press **Ctrl+S** to create the file. Ferlie reads and writes UTF-8, keeps LF and CRLF line endings as they are, and highlights syntax for common languages. For the full list of keys and the quirks of individual terminals, see the [keyboard and terminal guide](docs/compatibility.md).

## Configuration and themes

Ferlie works without a config file. When you want one, **View → Appearance** (F6) writes it for you with **Save as default**, or you can edit it by hand.

| Platform | Config file |
| --- | --- |
| Linux | `~/.config/ferlie/config.toml` |
| macOS | `~/Library/Application Support/ferlie/config.toml` |

```toml
theme = "dark"        # dark, light, mono
accent = "teal"       # teal, blue, violet, amber, rose
tab_size = 4
line_numbers = true
word_wrap = true
mouse = true
```

`NO_COLOR` or `TERM=dumb` switches to monochrome. Every option, with its default, is in the [configuration guide](docs/configuration.md).

## Platforms

| | Intel and AMD (x86_64) | ARM64 |
| --- | --- | --- |
| **Linux** | Supported | Supported |
| **macOS** | Supported | Supported |

Each platform builds and passes the test suite on its own GitHub Actions runner. The release assets are named by platform only: `linux-x86_64`, `linux-arm64`, `macos-x86_64`, and `macos-arm64`.

Terminal behavior varies. Ferlie has been exercised in xterm, in tmux, and over OpenSSH, and on macOS by the maintainer. Terminal.app, iTerm2, Ghostty, Windows Terminal, and the Linux console have not been tested systematically. On Windows, run the Linux build over SSH or in WSL. The [verification report](docs/verification.md) records exactly what was tested, and the [compatibility guide](docs/compatibility.md) covers the clipboard. Over SSH, copy and paste use Ferlie's own clipboard, and your terminal's native Paste command sends local clipboard text.

## Documentation

[Keyboard and terminal guide](docs/compatibility.md) · [Configuration](docs/configuration.md) · [Architecture and file safety](docs/architecture.md) · [Workspace design](docs/workspace-design.md) · [Verification](docs/verification.md) · [Release guide](docs/releasing.md) · [Changelog](CHANGELOG.md)

## Contribute

Bug reports, ideas, documentation fixes, and code changes are all welcome.

- If something goes wrong, include your Ferlie version, operating system, terminal, and the steps to reproduce it. [Open an issue](https://github.com/t7spotter/ferlie/issues/new)
- Run the project checks and describe what you tested. [Open a pull request](https://github.com/t7spotter/ferlie/pulls)

```sh
cargo build --locked
cargo run --locked -- +2:1 README.md
cargo test --locked
python3 tests/pty_editor.py target/debug/ferlie
python3 tests/installer.py target/debug/ferlie
```

Python is used only by the test harness. The application is a standalone native executable.

## Donate

Ferlie is free and MIT licensed. If it makes your day a little easier, you can support its development with a donation. Use the copy button on an address block, and check the asset and network before you send.

> [!IMPORTANT]
> Send only the assets listed under each network. A transfer on the wrong network can be lost for good.

### <img src="docs/media/crypto/bnb.svg" alt="" width="28" height="28" align="absmiddle"> <img src="docs/media/crypto/usdt.svg" alt="" width="28" height="28" align="absmiddle">&nbsp; BNB Smart Chain (BEP-20)

Send only **BNB** or **USDT** on **BNB Smart Chain (BEP-20)**.

```text
0xF437913564BF4Bd692D13Ef82d743ca34A39ddEB
```

### <img src="docs/media/crypto/trx.svg" alt="" width="28" height="28" align="absmiddle"> <img src="docs/media/crypto/usdt.svg" alt="" width="28" height="28" align="absmiddle">&nbsp; Tron (TRC-20)

Send only **TRX** or **USDT** on **Tron (TRC-20)**.

```text
TK9ikErpWaWCtgBKnLoWw4uNvrn5ZKUTkK
```

### <img src="docs/media/crypto/btc.svg" alt="" width="28" height="28" align="absmiddle">&nbsp; Bitcoin

Send only **BTC** on **Bitcoin**.

```text
bc1q8qw8048uqt5z39xy2u98epwl2yhc5tz9nmkeqy
```

## License

Ferlie is released under the [MIT license](LICENSE). The name comes from the Scots word for a wonder or marvel.
