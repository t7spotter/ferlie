# Ferlie

A small, mouse-friendly terminal editor for Linux and macOS. Open a file, click where you want to edit, and use the same selection, copy, and undo shortcuts you already know. It runs in a local terminal or an SSH session.

![Ferlie editing a service configuration in xterm](docs/editor.png)

[Watch a real editing session](docs/editor.cast) · [Keyboard and terminal guide](docs/compatibility.md) · [Configuration](docs/configuration.md) · [Build checks](https://github.com/t7spotter/ferlie/actions/workflows/ci.yml) · [Contribute](#contribute) · [Donate](#donate)

## Install

### Install a release binary

Install the latest release on Linux or macOS. [GitHub Releases](https://github.com/t7spotter/ferlie/releases)

```sh
curl -fsSL https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh | sh
```

To inspect the installer and pin a release, download the script and pass the version you want.

```sh
curl -fsSLo install.sh https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh
less install.sh
sh install.sh --version v0.3.0
```

The installer selects an x86_64 or ARM64 binary, verifies its SHA-256 checksum, and installs it to `$XDG_BIN_HOME` or `~/.local/bin`. Pass `--bin-dir /your/bin` to choose another directory. Pass `--repo OWNER/REPO` to use a fork or another release repository.

### Update or uninstall

A standalone installation checks GitHub for a newer release at most once a day. The check runs in the background, so it never delays opening or closing the editor, and it stays silent when you are offline. When a newer release is available, the footer mentions it when Ferlie opens, and one line after you quit shows the update command. Nothing installs without your command. Set `update_check = false` in the configuration file or `FERLIE_NO_UPDATE_CHECK=1` in the environment to turn the check off. Copies installed by Homebrew, Cargo, Nix, Snap, or a system package manager never check and leave updates to that package manager. For those copies, `ferlie --update` and `ferlie --uninstall` name the package manager to use instead.

In Ferlie 0.3.0 and later, run `ferlie --update` to update a standalone installation to the latest GitHub release. Ferlie updates the executable you launch and verifies the download before replacing it. This works over SSH without an interactive terminal and keeps your config and recovery drafts. Run `ferlie --version` to check the installed version.

If your binary predates `--update`, rerun the latest-release install command with the same `--bin-dir` you used originally. For a Cargo-managed installation, rerun the Cargo install command with `--force`.

In Ferlie 0.2.0 and later, run `ferlie --uninstall` on the machine where Ferlie is installed. It removes the executable you launched and preserves config and recovery files. If you have multiple copies or installed outside `PATH`, run the copy you want to remove by its full path. The command also works over SSH without an interactive terminal.

For Ferlie 0.1.0, use the installer’s uninstall option. Pass the same `--bin-dir` if you supplied one when you installed Ferlie.

```sh
curl -fsSL https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh | sh -s -- --uninstall
```

For a Cargo-managed installation, use `cargo uninstall ferlie` to update Cargo’s installation records.

### Build from source

Use Rust 1.88 or newer to build and install from GitHub.

```sh
cargo install --locked --git https://github.com/t7spotter/ferlie.git
ferlie --version
```

## Everyday editing

```sh
ferlie
ferlie /etc/nginx/nginx.conf
ferlie +24:8 server.toml
ferlie first.txt second.txt
```

Open a new path and press **Ctrl+S** to create the file. **File → Save as** writes a copy to a new path. Click **File**, **Edit**, or **View** for actions, or press **F10** and use the arrow keys to navigate the menus.

Click **×** on a tab to close it. Click **Close** after **Help** in the footer to quit Ferlie. Ferlie prompts you to save or discard any affected unsaved changes.

To jump to a tab, hold **Control** on macOS or **Alt** on Linux and press **1–9** on the top row. Use **0** for tab 10. The terminal must forward the shortcut to Ferlie.

In **Open** and **Save as**, type a path to see matching suggestions. Type `/` to browse from the root, `~/` for your home directory, or a relative path from your working directory. Use **Up** and **Down** to highlight a suggestion, then press **Tab** or **Enter**, or click it. Selecting a directory shows its contents. **Open** also suggests existing files. In **Save as**, type a new filename and press **Enter** to save.

| Action | Shortcut |
| --- | --- |
| Save / quit / open | Ctrl+S / Ctrl+Q / Ctrl+O |
| Select all / extend selection | Ctrl+A / Shift+Arrow |
| Copy / cut / paste | Ctrl+C / Ctrl+X / Ctrl+V |
| Undo / redo | Ctrl+Z / Ctrl+Y |
| Find / find and replace / go to line | Ctrl+F / Ctrl+H or F4 / Ctrl+G |
| Word movement / line edges | Ctrl+Left or Right / Home or End |
| Help / temporarily disable mouse capture | F1 / F2 |
| Customize appearance | F6 |

Click to place the caret. Drag to select. Double-click selects a word and triple-click selects a logical line. For longer files, drag the scrollbar on the right or click its track to jump through the file. Use your terminal’s native Paste command for local clipboard text during SSH sessions. The editor reports which clipboard it used for copy and paste.

Toggle **View → Minimap** to show a compact file overview next to the scrollbar. The highlighted band marks the visible lines. Click the minimap to jump to a different part of the file.

Open **View → Appearance** to preview themes, accent colors, and editor layout. Choose **Apply** for this session or **Save as default** for future launches.

Ferlie supports UTF-8, LF and CRLF, configurable tabs and wrapping, syntax highlighting, and tabs for multiple files. In-place saves use a same-directory atomic replacement after checking for external edits. If the file changed on disk, use **Save as** to keep your draft in a separate file.

## Development

```sh
cargo build --locked
cargo run --locked -- +2:1 README.md
cargo test --locked
python3 tests/pty_editor.py target/debug/ferlie
python3 tests/installer.py target/debug/ferlie
```

Python is used by the development test harness. The application is a standalone native executable.

[Architecture and file safety](docs/architecture.md) · [Verification](docs/verification.md) · [Release guide](docs/releasing.md) · [Changelog](CHANGELOG.md)

## Contribute

👋 Contributors are welcome. Bug reports, feature ideas, documentation fixes, and code changes all help improve Ferlie.

- If something goes wrong, include your Ferlie version, operating system, terminal, and the steps to reproduce it. [Open an issue](https://github.com/t7spotter/ferlie/issues/new)
- Run the project checks and describe what you tested when you submit a fix or improvement. [Development checks](#development) · [Open a pull request](https://github.com/t7spotter/ferlie/pulls)

## Donate

💛 If Ferlie makes your day a little easier, you can support its development with a donation. Use the copy button on an address block and select the matching network in your wallet.

### 🟡 BNB Smart Chain

Send only **BNB** or **USDT** on **BNB Smart Chain (BEP-20)**.

```text
0xF437913564BF4Bd692D13Ef82d743ca34A39ddEB
```

### 🔺 Tron

Send only **TRX** or **USDT** on **Tron (TRC-20)**.

```text
TK9ikErpWaWCtgBKnLoWw4uNvrn5ZKUTkK
```

### ₿ Bitcoin

Send only **BTC** on **Bitcoin**.

```text
bc1q8qw8048uqt5z39xy2u98epwl2yhc5tz9nmkeqy
```

## License

MIT licensed. The name **Ferlie** comes from the Scots word for a wonder or marvel.
