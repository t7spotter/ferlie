# Verification report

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

Native ARM64 execution, macOS linking and terminal interaction, Wayland clipboard behavior, and OSC 52 acceptance by specific host terminals still need direct testing. Terminal.app, iTerm2, Ghostty, and Windows Terminal were considered when choosing compatibility fallbacks. The actual terminal-emulator screenshot was captured in xterm.

External changes are checked at save time. A non-cooperating writer can race the final check. Save As requires a fresh path, and files over 128 MiB are rejected. The [architecture notes](architecture.md) describe recovery, long-line behavior, syntax limits, and filesystem trade-offs.
