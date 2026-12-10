# Verification report

## Unreleased changes after 0.5.0

Verified on December 10, 2026, on Linux x86_64 (Intel Xeon Gold 6230R, four exposed CPUs) with Rust 1.100.1 and the declared minimum, Rust 1.88.0. The host was busy throughout, with a load average near 35, so timings below are medians of alternating runs at raised scheduling priority. Treat differences under about 1 ms as noise.

| Check | Result |
| --- | --- |
| Formatting and Clippy | Passed with warnings treated as errors for Linux, `aarch64-apple-darwin`, and `x86_64-apple-darwin`, including test code. The macOS targets were type-checked only |
| Rust tests | 41 passed on Rust 1.100.1 and on Rust 1.88.0. New tests cover the update state, version and package-manager rules, Replace All caret mapping, incremental highlighting against a full parse, a block comment opened 150 lines above an edit, the long-line index against a full scan, the scrollbar decision against a full-width layout, metadata-only conflicts, hidden content changes, and umask permissions. Unit tests use default settings instead of the user's configuration |
| Real PTY interaction | 28 tests. As root, 27 passed and one that needs an unprivileged user was skipped. As `nobody`, all 28 passed. Both runs used the release binary and were repeated. Added coverage: terminal hangup with and without SIGHUP, background release checks, offline, missing curl, hanging and slow requests, concurrent editors, short sessions, damaged, symbolic-link, and unwritable state, opt-outs, a Homebrew-style copy, an unwritable install folder, Backspace sending ^H, an unwritable file folder, and a 600-key input burst |
| Installer | 7 passed as root and as `nobody` |
| OpenSSH loopback | A private `sshd` on 127.0.0.1 ran the editor through `ssh -tt`. After the SSH client was killed with unsaved text, the editor exited and wrote a recovery draft in each of 8 runs, 2 of them with the final binary. The 0.5.0 binary kept running with no draft |
| tmux | `tests/terminal_environments.py tmux` passed. The new `tmux-hangup` mode killed the tmux server with unsaved text. The editor exited and wrote a draft. The 0.5.0 binary failed this check |
| Native X11 clipboard | Passed on a private Xvfb display |
| Build-time opt-out | A build with `FERLIE_NO_UPDATE_CHECK=1` made no request and showed no notice with a newer release cached. A normal build made one request and showed both notices |
| macOS execution, Wayland, ARM64 execution | Not tested in this round. The macOS hang-up check uses `select` because macOS `poll` does not support terminal devices. That choice still needs a run on macOS |

### Performance before and after

Same machine and benchmark script for both binaries. The unreleased column combines alternating runs of the final code with a confirming run of the exact final binary. Typing latency is the time from one key to the end of the frame it causes in a 120 × 40 PTY. Startup is the first painted frame in a 100 × 30 PTY.

| Measurement | 0.5.0 | Unreleased |
| --- | ---: | ---: |
| Stripped release binary | 4,980,088 bytes | 4,368,480 bytes (−12.3%) |
| Startup, plain text, release check answered at once | 10–14 ms | 6–8 ms |
| Startup, plain text, real GitHub request | 82–122 ms (one 764 ms outlier) | 6–7 ms |
| Startup, plain text, blackholed network | 2,019–2,025 ms | 6 ms |
| Startup, 49-byte Rust source | 50–79 ms | 49–56 ms |
| Typing in a small file | 0.44 ms | 0.43–0.53 ms |
| Typing at the end of a 50 MiB file | 0.93–0.98 ms | 0.91–1.01 ms |
| CPU per keystroke at the end of a 50 MiB file | 0.93–1.00 ms | 1.00–1.10 ms |
| Typing at the end of an 8 MiB non-ASCII line | 1,132–1,224 ms | 291–306 ms |
| Left Arrow on an 8 MiB non-ASCII line | 1,203–1,251 ms | 0.75–0.79 ms |
| Typing at the end of a 900 KB wrapped line | 64–77 ms | 39–52 ms |
| Typing at the end of a 300 KB wrapped non-ASCII line | 33–35 ms | 17–18 ms |
| Left Arrow on a 300 KB wrapped non-ASCII line | 3.8–5.0 ms | 1.0–1.3 ms |
| Startup, `.log` or extensionless file | 15–19 ms | 15–21 ms |
| Typing at the top of a 19,000-line Rust file | 5–7 ms | 6–7 ms |
| Typing at the end of a 19,000-line Rust file | 31–32 ms | 1.1 ms |
| Wheel scrolling a 50 MiB file | 0.83–0.87 ms | 0.78–0.90 ms |
| First-frame memory, small file / 50 MiB file | 4.8 / 62.1 MiB | 4.6 / 61.7 MiB |
| Idle CPU over 5 seconds | 0.00 s | 0.00 s |

Edit-and-save times varied by up to 5× between identical runs on the busy disk and showed no consistent difference. A focused nine-run comparison measured 28–38 ms for 0.5.0 and 21–29 ms for the unreleased build. Typing on a long non-ASCII line still rebuilds that line's position index once per edit, which is the remaining 0.3 s.

```sh
cargo build --locked --release
python3 tests/benchmark.py target/release/ferlie
python3 tests/terminal_environments.py target/release/ferlie tmux-hangup
```

## Ferlie 0.1.0

Ferlie 0.1.0 was verified locally on Linux x86_64 with Rust 1.100.1.

| Check | Result |
| --- | --- |
| Formatting and Clippy | Passed with warnings treated as errors |
| Rust tests | 17 passed. Covered Unicode rope boundaries, selection and history, wrap and tab hit tests, filename layout in narrow headers, overlays, syntax colors, file identity, permissions, extended attributes, and line endings |
| Real PTY interaction | 10 passed against the static release as an unprivileged user. Covered click and drag, double- and triple-click, keyboard selection, clipboard, redo, paste, search and replace, tabs, file conflicts, save errors, resize, and signal recovery |
| Installer | 3 passed using local release fixtures served by a mock downloader. Covered install, execution, upgrade, checksum failure, unsupported platform handling, and uninstall |
| OpenSSH loopback and tmux | Both passed mouse positioning, bracketed paste, save, and quit |
| Native X11 clipboard | Multiline copy and paste passed between two editor processes on a temporary X11 display |
| OSC 52 | PTY verified the transmitted write sequence and the reported editor clipboard fallback |
| Linux release binaries | x86_64 and ARM64 musl binaries linked statically and matched their generated checksums. The x86_64 release ran locally |
| macOS | Intel and Apple Silicon targets type-checked, including test code |
| GitHub Actions | Both workflow files parsed locally. Hosted checks, release publication, and live asset downloads await the first push |

The filename highlight was checked in xterm with the dark theme at 84 columns and the light theme at 55 columns. The monochrome rendering tests cover the compact header, the centered filename, and its unsaved-change indicator. The [screenshot](editor.png) shows the dark theme. The [terminal recording](editor.cast) shows selection, search, editing, and saving. Play it with `asciinema play docs/editor.cast`.

## Appearance customizer

On Linux x86_64 with Rust 1.100.1, formatting and Clippy passed along with 18 Rust tests, 12 PTY tests run as an unprivileged user, and 3 installer tests. The PTY suite used `TERM=xterm-256color` and covered menu entry, live preview, cancel, session apply, saved settings after restart, and retry after a save error. A local `xterm-direct` display was used to inspect both color themes at 80 × 19 and `NO_COLOR` at 51 × 18.

## Command-line uninstall

On Linux x86_64, an unprivileged installer test invoked `ferlie --uninstall` without a terminal. The launched executable was removed, and the second installation, configuration, and recovery draft were preserved.

## Performance

Measured on Linux x86_64 with an Intel Xeon Gold 6230R and four exposed CPUs. The stripped x86_64 release binary was 4.58 MiB. Medians use nine launches for small files and five for each larger file. Startup includes spawning the process under a 100 × 30 PTY and painting its first frame. Save time includes a one-character edit, file and directory synchronization, and the saved status. The filesystem cache was warm for repeated runs.

| Input | Startup | First-frame RSS | Edit and save |
| --- | ---: | ---: | ---: |
| 28-byte plain text | 14 ms | 2.55 MiB | 135 ms |
| 47-byte TOML | 14 ms | 2.55 MiB | 98 ms |
| 49-byte Rust source with syntax highlighting | 203 ms | 10.38 MiB | 32 ms |
| 50 MiB multiline text | 401 ms | 66.99 MiB | 534 ms |
| 8 MiB single-line text | 212 ms | 20.80 MiB | 300 ms |

The plain-text idle test recorded zero CPU time at the kernel counter's resolution over five seconds. The extra startup time for Rust source includes loading and preparing Syntect grammars.

```sh
cargo build --locked --release --target x86_64-unknown-linux-musl
python3 tests/benchmark.py target/x86_64-unknown-linux-musl/release/ferlie
```

## Remaining platform verification

Native ARM64 execution, macOS linking and terminal interaction, including the hang-up check, Wayland clipboard behavior, and OSC 52 acceptance by specific host terminals still need direct testing. Terminal.app, iTerm2, Ghostty, and Windows Terminal were considered when choosing compatibility fallbacks. The actual terminal-emulator screenshot was captured in xterm.

External changes are checked at save time. Metadata-only changes pass after a byte comparison. A non-cooperating writer can race the final check. Save As requires a fresh path, and files over 128 MiB are rejected. The [architecture notes](architecture.md) describe recovery, long-line behavior, syntax limits, and filesystem trade-offs.
