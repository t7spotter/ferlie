<div align="center">

<img src="docs/media/ferlie-mascot.svg" alt="" width="120">

# Ferlie

**Terminal editing, without the learning curve.**

A modern, lightweight, mouse-friendly terminal text editor for Linux and macOS, written in Rust.<br>
Click, drag, copy, paste, undo. It works the way you already expect, locally and over SSH.

[![Release](https://img.shields.io/github/v/release/t7spotter/ferlie?color=2faeb0)](https://github.com/t7spotter/ferlie/releases)
[![Checks](https://github.com/t7spotter/ferlie/actions/workflows/ci.yml/badge.svg)](https://github.com/t7spotter/ferlie/actions/workflows/ci.yml)
[![MIT license](https://img.shields.io/badge/license-MIT-2faeb0)](LICENSE)

[Install](#install) · [See it work](#see-it-work) · [Compare](#how-ferlie-compares) · [Shortcuts](#essential-shortcuts) · [Docs](#documentation)

<img src="docs/media/hero.gif" alt="Ferlie in a terminal: click to place the caret, drag to select, cut and paste, find and replace, open files with path completion, and switch the accent color" width="860">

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
- **Careful with your files.** Saves are atomic and check for outside changes first. If the terminal closes, your unsaved work is written to a recovery draft.

## See it work

Every animation here is a recording of the real editor, not a mock-up. Only the pointer, the click rings, and the captions are drawn on afterward. [How they are made](docs/media/README.md)

### Point, click, type

<img src="docs/media/mouse.gif" alt="Clicking to place the caret, double-clicking a word and typing to replace it, triple-clicking a line, deleting it, undoing, then dragging to select, copying, and pasting" width="860">

Click to place the caret. Double-click selects a word and triple-click selects a line. Drag across anything else. Type over a selection to replace it. The wheel and the scrollbar work, and **View → Minimap** gives long files a clickable overview.

### Many files, one window

<img src="docs/media/files.gif" alt="Opening files with live path suggestions, switching between tabs by clicking, closing a tab, and saving a copy with path completion" width="860">

Every file opens in its own tab. Click a tab to switch, click **×** to close it, or press **Ctrl+Page Up** and **Ctrl+Page Down**. In **Open** and **Save as**, matching files and folders appear as you type. Use **Up** and **Down**, **Tab**, or a click to complete a path. Type `~/` to start at your home folder or `/` to browse from the root.

### Work in a folder, side by side

Run `ferlie .` to open the current folder. Click a folder to expand it or a file to open it. Expanded folders update when files are added, removed, or renamed from another program. Dotfiles and dot folders appear by default. **Files** or **Ctrl+B** hides or reveals the tree. Use **Folder…** to browse a different folder in the same session.

Open two files and drag a tab toward the edge of the editor. Release when the split marker appears. Click either editor to type there, or drag the divider to give it more room. Drag along a tab strip to reorder tabs. **View** also has the split, focus and join commands.

Click **Terminal** or press **Ctrl+J** to open a shell at the Files root. Run your usual commands and click back into the editor while they run. Drag the Files or Terminal title or divider to resize. Scroll either panel with its scrollbar. **Hide** or **Ctrl+J** hides the panel and keeps the shell alive. Click its name to switch sessions or use **New** to start another. **End** closes the selected session after confirmation. Press **F10**, then **Enter**, to return from a shell to the editor by keyboard. [Keyboard and terminal guide](docs/compatibility.md)

### Find and replace

<img src="docs/media/find.gif" alt="Searching with every match highlighted and counted, jumping between matches, replacing all with one click, and undoing the replacement with a single Ctrl+Z" width="860">

**Ctrl+F** highlights every match while you type and tells you where you are, like "2 of 3". **Enter** jumps to the next one. **F4** opens find and replace, where you can replace matches one by one or all at once. A single **Ctrl+Z** undoes a Replace all.

### Make it yours

<img src="docs/media/look.gif" alt="Previewing the dark, light, and monochrome themes and several accent colors in the Appearance dialog, applying a light theme, then resizing the terminal as the layout adapts" width="860">

Press **F6** to open Appearance and preview changes before you apply them. Choose a dark, light, or monochrome theme and one of five accent colors, and toggle line numbers, word wrap, syntax colors, the active-line highlight, and the mascot. **Save as default** keeps your choice. The layout follows the size of your terminal, from a wide window to a small tmux pane.

## Small, quick, careful

- **Written in Rust.** The release binaries are 3.3 to 4.5 MB, depending on the platform.
- **Fast to start.** About 7 ms to the first frame for a plain text file, and about 87 ms for a small source file with syntax highlighting. A 50 MiB file opens in 145 to 170 ms.
- **Light on resources.** About 2.5 MiB of memory at the first frame for a small file, and no measurable CPU use while idle.
- **Responsive.** A keystroke takes about a millisecond to appear in a small file and about 2 ms at the end of a 50 MiB file.
- **Never waits for the network.** A standalone install checks GitHub for a new release in the background, at most once a day. It never delays opening or closing the editor and stays silent when you are offline. Turn it off with `update_check = false` or `FERLIE_NO_UPDATE_CHECK=1`.
- **Safe saves.** Ferlie writes to a private temporary file in the same folder and replaces the original atomically. It keeps permissions, ownership, and extended attributes where it can. Before replacing a file, it compares it byte for byte with the text it last read or wrote, so a change made by another program is never overwritten silently. If the file changed, **Save as** keeps your draft in a separate file.
- **Recovery for unsaved work.** If your terminal closes, your SSH connection drops, or Ferlie receives a termination signal, it exits and writes a private draft for every tab with unsaved changes. It tells you where the drafts are. This is not autosave: a `kill -9` or a power failure cannot be caught.
- **Conservative with unusual files.** Hard-linked files open read-only, and special files, invalid UTF-8, and binary data are rejected instead of being risked.

These numbers come from `tests/benchmark.py` run twice against the published v0.7.0 `linux-x86_64` binary, on a 4-vCPU Xeon Gold 6230R virtual machine. Your hardware will differ. The [verification report](docs/verification.md) has the full table and the method.

## How Ferlie compares

Nano and Vim are excellent, available almost everywhere, and far more configurable than Ferlie. This table is about what each editor does **out of the box**, before you edit a config file. It uses Nano 7.2 and Vim 9.1 as the reference. Both can be configured to do more than their defaults show.

| | Ferlie | Nano | Vim |
| --- | --- | --- | --- |
| **Editing model** | Modeless | Modeless | Modal |
| **Everyday keys** | Ctrl+S, C, X, V, Z, Y | Ctrl+S, plus its own keys for the rest | `:w`, `y`, `p`, `u`. `mswin.vim` adds Ctrl keys |
| **Mouse** | On by default | `set mouse` | `'mouse'`. Depends on build |
| **Menus** | Clickable, or F10 | Clickable shortcut bar with mouse on | Menu bar in gVim only |
| **Multiple files** | Tabs and two side-by-side editor groups | Buffers, Alt+< and Alt+>. No tab bar | Tab pages. Clickable with mouse on |
| **Path completion** | Live suggestion list | Tab completion and a file browser | Tab completion. `wildmenu` is on |
| **Learning curve** | Minutes | Short | Steep, then powerful |
| **After a crash or closed terminal** | Recovery drafts | Emergency `.save` files | Swap files, which also survive a kill |
| **Availability** | One-line install | Often preinstalled | Often preinstalled |

Pick Vim when you want modal speed, macros, plugins, and an ecosystem that lasts a career. Pick Nano when you want a tiny editor that is probably already installed. Pick Ferlie when you want to click, select, and type like you do everywhere else, with nothing to configure first. Ferlie is a younger project than either.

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
| Menus | F10, or click File, Edit, View, Help |
| Appearance | F6 |
| Help | F1 |
| Mouse capture off, for your terminal's own selection | F2 |

Open a file at a line and column with `ferlie +24:8 server.toml`, or open several at once with `ferlie first.txt second.txt`. Open a path that does not exist and press **Ctrl+S** to create the file. Ferlie reads and writes UTF-8, keeps LF and CRLF line endings as they are, and highlights syntax for common languages. For the full list of keys and the quirks of individual terminals, see the [keyboard and terminal guide](docs/compatibility.md).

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

[Keyboard and terminal guide](docs/compatibility.md) · [Configuration](docs/configuration.md) · [Architecture and file safety](docs/architecture.md) · [Verification](docs/verification.md) · [Release guide](docs/releasing.md) · [Changelog](CHANGELOG.md)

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
