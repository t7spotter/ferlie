# Verification report

## Workspace release check

Verified on December 13, 2026 on Linux x86_64 (Ubuntu 24.04, kernel 6.8.0-151) with Rust 1.100.1 and the minimum Rust 1.88.0, from commit 4318d4d, the 0.9.0 release commit. tmux was 3.4. Nothing was published or tagged.

| Check | Result |
| --- | --- |
| Formatting and Clippy | Passed with warnings treated as errors for all targets |
| Rust tests | 58 passed on Rust 1.100.1 and on Rust 1.88.0. The new case checks that menus without shortcuts keep their labels whole |
| Release target compile checks | Rust 1.88.0 checked `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` |
| Package | `cargo package --locked` built and verified the 36-file package. It was not uploaded |
| Real PTY interaction | The debug build passed 38 as `nobody`. The debug and release builds each passed 37 as root, with the unwritable-parent test skipped. The static musl release build passed 37 as root with the same skip |
| Installer | 7 passed as root and 7 as `nobody` on the debug build, and 7 on the musl build |
| tmux 3.4 and X11 | The tmux, tmux hangup and X11 smoke tests passed. The X11 test ran under Xvfb |

An earlier run in this pass failed nine update-check PTY tests. The cause was the test environment, not the editor: the build reads `FERLIE_NO_UPDATE_CHECK` at compile time, and the script had exported it before building. A clean rebuild passed every check above.

In the final pass, the root debug PTY run failed `test_tab_press_selects_and_closes_during_rapid_editing` once. The editor printed nothing for four seconds after the last Ctrl+S, right after the package and multi-target builds. The test passed in 80 quiet isolated runs, in 30 runs beside six busy loops on four CPUs, and in three more full suite runs. The cause is not proven. A save stalled on a busy disk fits the evidence, and the four-second wait in the test may be too short on a loaded runner.

Not repeated in this pass: the OpenSSH loopback hangup test. Native macOS and Linux ARM64 runs, GUI terminal emulators such as Terminal.app and iTerm2, and high-latency network filesystems remain unverified.

### Static build against the 0.8.2 baseline

Measured on the same four-vCPU Intel Xeon Gold 6230R machine. Both builds were `cargo build --locked --release --target x86_64-unknown-linux-musl` with Rust 1.100.1, the kind of binary the installer downloads. `tests/benchmark.py` ran three times per build, alternating baseline and workspace, with both panels closed. The baseline is commit 03244f7. Each cell shows the lowest and highest of the three medians.

| Measurement | 0.8.2 baseline | Workspace |
| --- | ---: | ---: |
| Binary size | 4,535,848 bytes | 4,814,376 bytes |
| Startup, plain text | 10.66–14.8 | 6.99–12.82 |
| Startup, 49-byte Rust source | 103.95–138.8 | 97.6–141.84 |
| Startup, 50 MiB file | 205.9–279.19 | 191.19–254.01 |
| Startup, 8 MiB single-line file | 67.12–87.95 | 70.57–96.34 |
| First-frame memory, small file (MiB) | 2.59–2.59 | 2.85–2.85 |
| First-frame memory, 50 MiB file (MiB) | 67.05–67.05 | 67.32–67.32 |
| Typing in a small file (ms) | 0.62–1.31 | 0.48–0.97 |
| Typing at the end of a 50 MiB file (ms) | 1.22–1.76 | 1.06–2.02 |
| Typing at the end of an 8 MiB non-ASCII line (ms) | 334.72–356.17 | 332.32–384.04 |
| Typing at the end of a 900 KB wrapped line (ms) | 63.1–65.16 | 53.04–69.67 |
| Typing at the top of a 19,000-line Rust file (ms) | 9.7–11.65 | 10.35–12.79 |
| Edit and save, small file (ms) | 26.83–136.65 | 23.3–115.54 |
| Edit and save, 50 MiB file (ms) | 532.16–701.85 | 619.6–854.5 |
| Wheel scrolling a 50 MiB file (ms) | 1.15–2.83 | 0.94–1.6 |
| Idle CPU over 5 s | 0.0 s | 0.0 s |

The machine was noisier than on December 11, so every cell is slower than in the earlier tables, for the baseline as well. The two builds overlap on every row. The consistent differences are the binary, which is 278,528 bytes (6.1 percent) larger, and first-frame memory, which is 0.26 MiB higher. Saving the 50 MiB file was 23 percent slower at the median in this run, but the ranges overlap and the December 12 glibc comparison measured the workspace faster. A rerun on a quiet machine would settle it.

## Workspace panel shortcuts

Verified on December 12, 2026 on Linux x86_64. Formatting, Clippy, and the locked release build passed. Both Rust 1.100.1 and Rust 1.88.0 passed 57 Rust tests. All seven installer tests passed. The PTY suite passed all 38 cases as `nobody` and 37 as root, where one permission case was skipped.

The new PTY test also passed against the release build. It toggles Files from both the editor and the shell, hides a shell with a partially typed command, saves an edit while the panel is hidden, and uses Enter to run the pending command after reopening the panel.

## Panel resizing, scrollbars, and dotfiles

Verified on December 12, 2026 on Linux x86_64. Formatting, Clippy, and the locked release build passed. Rust 1.100.1 and Rust 1.88.0 each passed 57 unit tests. The PTY suite passed all 37 cases as `nobody` and 36 as root, where one permission case was skipped. All seven installer tests passed. Rust 1.88.0 checked the Linux musl and macOS release targets for x86_64 and ARM64.

The new PTY cases resize both panels from their titles and dividers, preserve a drag across an outer terminal resize, and apply the final position when release arrives outside the panel or without a motion report. They check the guest's `stty size`, click and drag both scrollbars to the ends, and expand a dot folder with a dotfile inside. The menu test hides dotfiles and shows them again. Both new cases passed through tmux 3.4 and against the local release build.

## Tab clicks and live file tree refresh

Verified on December 12, 2026 on Linux x86_64 with Rust 1.100.1 and Rust 1.88.0. Formatting, Clippy, and the release build passed. Both Rust versions passed 57 unit tests. The PTY suite passed all 35 cases as `nobody` and 34 as root, where one permission case was skipped. All seven installer tests passed. The two regression cases also passed against the release binary.

The tab regression sends a press and a keystroke before the mouse release, then closes a dirty background tab through × and cancels its confirmation. A Ratatui buffer test checks that editing leaves the click targets in place in the header, a regular strip and a compact strip. The Files regression creates files outside Ferlie in the root and an expanded subfolder, then renames and edits one using the retained tree. The tmux 3.4 smoke test exercised tab drag, shell traffic and saving in the right editor. Rust 1.88.0 also compiled the Linux musl and macOS release targets for x86_64 and ARM64.

## Workspace development build

Verified locally on December 12, 2026 on Linux x86_64 with Rust 1.100.1 and the minimum Rust 1.88.0. The Python PTY fixture used `TERM=xterm-256color`. The workspace verification used `/bin/sh` for the integrated shell.

| Check | Result |
| --- | --- |
| Formatting and Clippy | Passed with warnings treated as errors for all targets in the host build |
| Rust tests | 56 passed on each Rust version. The new cases cover tab identity and drafts, pane breakpoints, and obsolete directory results |
| Release build | Built locally with `cargo build --locked --release` |
| Release target compile checks | Rust 1.88.0 checked all targets in the project on `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin` and `aarch64-apple-darwin` |
| Real PTY interaction | 33 passed as `nobody`. As root, 32 passed and the unwritable-parent test required an unprivileged user. The workspace cases exercise directory launch and refresh, hidden files, a symlink and FIFO, dragging to split, resizing to 1 × 1 and back, editing both groups, running two shells, hiding a live session, shell exit and interrupt, window size, stale root at spawn, a full-screen guest, Unicode, cursor queries, mouse coordinates, bracketed paste, scrollback, quit cancellation, and recovery with a foreground pipeline that ignores hangup and termination signals |
| Installer | 7 passed as root and 7 as `nobody` using local fixtures |
| tmux 3.4 | Passed the real mouse, bracketed paste, save and quit fixture. A workspace smoke test dragged a tab, ran a guest shell command, and saved in the right editor. Killing the separate tmux server also saved the dirty draft and stopped Ferlie |
| OpenSSH 9.6p1 loopback | A private `sshd` allocated a remote PTY. Closing the client while a guest pipeline was in the foreground stopped its job and recovered the unsaved editor draft |

Coverage is limited to the environments above. Native macOS and Linux ARM64 runs, GUI terminal emulators, and high-latency network filesystems remain unverified for this workspace build.

### Workspace performance

Measured both local glibc release builds on the same four-vCPU Intel Xeon Gold 6230R machine with Rust 1.100.1. The baseline uses the 0.8.2 source from before the workspace changes. `tests/benchmark.py` took nine small-file startup samples, five large-file startup samples, and fifteen typing samples per build. Both optional panels were closed.

| Measurement | 0.8.2 baseline | Workspace |
| --- | ---: | ---: |
| Binary size | 4,420,536 bytes | 4,681,480 bytes |
| Small text file startup | 7.87 ms | 7.69 ms |
| Small text file first-frame RSS | 4.66 MiB | 4.85 MiB |
| Small Rust file startup | 48.96 ms | 46.66 ms |
| 50 MiB text file startup | 147.94 ms | 140.06 ms |
| 50 MiB text file first-frame RSS | 61.86 MiB | 62.06 MiB |
| Typing in a small file | 0.51 ms | 0.57 ms |
| Typing at the end of a 50 MiB file | 1.60 ms | 1.31 ms |
| Editor CPU time over five idle seconds | 0.00 s | 0.00 s |

The build grew by about 255 KiB. Small-file typing differed by 0.06 ms. Save timings varied across separate runs. The 50 MiB edit and save ran in 547 ms in the baseline run and 711 ms in an early workspace build. A follow-up alternated the binaries across six saves each on the same file. Its medians were 657 ms before and 575 ms with the workspace, with ranges of 500–2,240 ms and 508–595 ms. The final workspace build measured 535 ms in the full suite. For small files the separate runs measured 26 ms and 77 ms. Alternating the baseline and final binaries across ten saves each yielded medians of 36 ms and 33 ms.

With the panels open at 120 × 22, expanding a directory with 5,000 entries showed the first file row after a median of 18.85 ms over seven runs. The listing stopped at the 4,096-entry limit. With continuous `yes` output in a guest, thirty keystrokes took a median of 0.73 ms and a maximum of 4.32 ms to appear in the editor. An idle open shell added 0.04 seconds of Ferlie CPU time over a five-second sample.

## Ferlie 0.7.0

Verified on December 11, 2026, on Linux x86_64 with Rust 1.97.1, in GitHub Actions on Linux x86_64 and ARM64 and macOS 15 Intel and Apple Silicon with the declared minimum Rust 1.88, and by the maintainer on macOS.

| Check | Result |
| --- | --- |
| Formatting and Clippy | Passed with warnings treated as errors, including test code |
| Rust tests | 49 passed locally. New tests check that every theme and accent keeps accent, warning, unsaved, and match colors apart, that dialogs stay below the header, and that status color follows the message tone at any width |
| Real PTY interaction | 29 tests. As root, 28 passed and one that needs an unprivileged user was skipped. As `nobody`, all 29 passed |
| Installer | 7 passed as root and as `nobody` |
| Interface captures | xterm 390 through tmux 3.4 on Xvfb, at 11 sizes from 20 × 6 to 200 × 60, in truecolor, 256 colors, 16 colors, and monochrome, in both themes. Every overlay was resized live from 200 × 60 to 1 × 1 and back without a crash |
| macOS | The maintainer checked the interface on a Mac. Terminal-by-terminal results were not recorded |
| Documentation images | `docs/editor.png` and `docs/editor.cast` show the 0.7.0 interface. The README animations are recorded from the real editor with the scripts in `docs/media/tools` |
| Not tested | Physical keyboards in automated runs, Windows Terminal, the Linux console |

### Performance

Measured on December 11, 2026, on the same Linux x86_64 machine as the 0.6.0 table (Intel Xeon Gold 6230R, four exposed CPUs, load average about 1). `tests/benchmark.py` ran at raised scheduling priority against two builds of 0.7.0 and the 0.6.0 numbers below come from the earlier report, so they were not measured side by side. Read differences under about 20 percent as noise.

- **Release asset.** The published `linux-x86_64` binary, a static musl build whose SHA-256 matched the release checksum. The benchmark ran twice, and each cell shows the two medians.
- **Source build.** Commit b445983 built with `cargo build --locked --release` on Rust 1.100.1, which links glibc. It ran once. This is the build type behind the 0.6.0 numbers, so it is the fair comparison for memory and for syntax-highlighted startup.

| Measurement | 0.6.0 source build | 0.7.0 source build | 0.7.0 release asset |
| --- | ---: | ---: | ---: |
| Binary size | 4,381,312 bytes | 4,411,720 bytes | 4,527,656 bytes |
| Startup, plain text | 6–9 ms | 8.5 ms | 7.0–7.1 ms |
| Startup, plain text, release check taking 2 s | 7–8 ms | 7.2 ms | 6.4–7.5 ms |
| Startup, 49-byte Rust source | 43–46 ms | 45.9 ms | 86–88 ms |
| Startup, 50 MiB file | 143–161 ms | 150 ms | 144–167 ms |
| Startup, 8 MiB single-line file | 51–55 ms | 46.7 ms | 50.6–51.0 ms |
| Typing in a small file | 0.75–0.80 ms | 0.67 ms | 0.75–0.96 ms |
| Typing at the end of a 50 MiB file | 1.50–1.75 ms | 1.21 ms | 1.75–2.10 ms |
| Typing at the end of an 8 MiB non-ASCII line | 270–276 ms | 270 ms | 271–273 ms |
| Left Arrow on an 8 MiB non-ASCII line | 1.3 ms | 1.07 ms | 1.1–1.4 ms |
| Typing at the end of a 900 KB wrapped line | 33–36 ms | 36.0 ms | 33.5–35.1 ms |
| Typing at the top of a 19,000-line Rust file | 6.3–7.3 ms | 7.1 ms | 7.2–7.9 ms |
| Typing at the end of a 19,000-line Rust file | 1.7 ms | 1.47 ms | 1.7–2.0 ms |
| Wheel scrolling a 50 MiB file | 1.5–2.3 ms | 1.07 ms | 1.4–1.7 ms |
| Edit and save, small file | 20–22 ms | 20.1 ms | 16.5–32.3 ms |
| Edit and save, 50 MiB file | 409–416 ms | 473 ms | 592–692 ms |
| First-frame memory, small file / 50 MiB file | 4.6 / 61.8 MiB | 4.6 / 61.8 MiB | 2.5 / 67.0 MiB |
| Idle CPU | 0.01 s over 10 s | 0.0 s over 5 s | 0.0 s over 5 s |

The release asset starts a syntax-highlighted file about twice as slowly as the glibc build and uses less memory at the first frame of a small file. The difference is probably the C library and allocator rather than a change in 0.7.0, but the 0.6.0 release asset was not measured to confirm that. Saving a 50 MiB file is the one row that looks slower than before. Since 0.6.0 it reads the file once more to compare bytes, and large writes depend on the disk cache, so the figure varied between runs.

```sh
cargo build --locked --release
python3 tests/benchmark.py target/release/ferlie
```

## Ferlie 0.6.0

Verified on December 10, 2026, on Linux x86_64 (Intel Xeon Gold 6230R, four exposed CPUs) with Rust 1.100.1 and the declared minimum, Rust 1.88.0, and in GitHub Actions on Linux x86_64 and ARM64 and macOS 15 Intel and Apple Silicon.

| Check | Result |
| --- | --- |
| Formatting and Clippy | Passed with warnings treated as errors for Linux, `aarch64-apple-darwin`, and `x86_64-apple-darwin`, including test code |
| Rust tests | 46 passed locally on Rust 1.100.1 and on Rust 1.88.0. 45 passed on each macOS runner, where the Linux extended-attribute test does not apply. New tests cover the update state and retry rules, version and package-manager rules, Replace All caret mapping, incremental highlighting against a full parse, a block comment opened 150 lines above an edit, the long-line index and wrapped-row columns against full scans, the scrollbar decision against a full-width layout, metadata-only conflicts, hidden same-size changes, umask and private-file permissions, unknown settings, and every byte value in the binary check. Unit tests use default settings instead of the user's configuration |
| Real PTY interaction | 29 tests. Locally as root, 28 passed and one that needs an unprivileged user was skipped. Locally as `nobody` and on both macOS runners, all 29 passed. Added coverage: terminal hangup with and without SIGHUP, a 600-key input burst, background release checks, offline, missing curl, hanging and slow requests, hourly retries after short sessions, concurrent editors, release requests ending with quit, SIGTERM, and hangup, damaged, symbolic-link, and unwritable state, opt-outs, a Homebrew-style copy, an unwritable install folder, Backspace sending ^H, and an unwritable file folder |
| Installer | 7 passed locally as root and as `nobody`, and on every CI runner |
| OpenSSH loopback | A private `sshd` on 127.0.0.1 ran the editor through `ssh -tt`. After the SSH client was killed with unsaved text, the editor exited and wrote a recovery draft in every run, including runs of the final binary. The 0.5.0 binary kept running with no draft |
| tmux | `tests/terminal_environments.py tmux` passed. The new `tmux-hangup` mode killed the tmux server with unsaved text. The editor exited and wrote a draft. The 0.5.0 binary failed this check |
| Native X11 clipboard | Passed on a private Xvfb display |
| Build-time opt-out | A build with `FERLIE_NO_UPDATE_CHECK=1` made no request and showed no notice with a newer release cached. A normal build made one request and showed both notices |
| Not tested | Wayland clipboard, Terminal.app, iTerm2, Ghostty, and real network outages on macOS. macOS ran in CI runners only |

### Performance before and after

Both binaries were measured on the same idle machine. Load averages stayed between 0.9 and 1.2 after 35 abandoned editor processes from earlier test runs were stopped. The benchmark ran at raised scheduling priority and alternated 0.5.0 and the final binary twice. The table shows the two medians for each binary. Typing latency is the time from one key to the end of the frame it causes in a 120 × 40 PTY. Startup is the first painted frame in a 100 × 30 PTY. The release check is answered by a local stub unless the row names a real request. The blackholed case routes curl through an unreachable proxy.

| Measurement | 0.5.0 | 0.6.0 |
| --- | ---: | ---: |
| Stripped release binary | 4,980,088 bytes | 4,381,312 bytes (−12.0%) |
| Startup, plain text | 9–10 ms | 6–9 ms |
| Startup, plain text, real GitHub request | 58–66 ms (one 695 ms outlier) | 5–7 ms |
| Startup, plain text, blackholed network | 2,018–2,021 ms | 5–6 ms |
| Startup, plain text, release check taking 2 s | 2,011–2,012 ms | 7–8 ms |
| Startup, 49-byte Rust source | 51–56 ms | 43–46 ms |
| Startup, 50 MiB file | 185–198 ms | 143–161 ms |
| Startup, 8 MiB single-line file | 56–59 ms | 51–55 ms |
| Startup, `.log` or extensionless file | 10–13 ms | 14–16 ms |
| Typing in a small file | 0.68–0.79 ms | 0.75–0.80 ms |
| Typing at the end of a 50 MiB file | 1.64–1.85 ms | 1.50–1.75 ms |
| CPU per keystroke at the end of a 50 MiB file | 1.63–1.67 ms | 1.53–1.70 ms |
| Typing at the end of an 8 MiB non-ASCII line | 1,091–1,105 ms | 270–276 ms |
| Left Arrow on an 8 MiB non-ASCII line | 1,054–1,077 ms | 1.3 ms |
| Typing at the end of a 900 KB wrapped line | 65–67 ms | 33–36 ms |
| Typing at the end of a 300 KB wrapped non-ASCII line | 32–34 ms | 19–20 ms |
| Left Arrow on a 300 KB wrapped non-ASCII line | 3.6–4.9 ms | 1.5–1.9 ms |
| Typing at the top of a 19,000-line Rust file | 5.8–6.3 ms | 6.3–7.3 ms |
| Typing at the end of a 19,000-line Rust file | 29 ms | 1.7 ms |
| Wheel scrolling a 50 MiB file | 1.5–1.7 ms | 1.5–2.3 ms |
| Edit and save, small file (11 runs per round) | 20–30 ms | 20–22 ms |
| Edit and save, 50 MiB file (7 runs per round) | 364–439 ms | 409–416 ms |
| First-frame memory, small file / 50 MiB file | 4.9 / 62.0 MiB | 4.6 / 61.8 MiB |
| Idle CPU over 10 seconds | 0.01 s | 0.01 s |

Saving now reads the file once more to compare it byte for byte with the text last read or written. That catches a same-size external change that coarse timestamps would hide. The read is usually served from the page cache, and save times stayed within run-to-run variation. Typing on a long non-ASCII line still rebuilds that line's position index once per edit, which is the remaining 0.27 s.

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

The filename highlight was checked in xterm with the dark theme at 84 columns and the light theme at 55 columns. The monochrome rendering tests cover the compact header, the centered filename, and its unsaved-change indicator. The [screenshot](history/editor-0.1.0.png) shows the dark theme. The [terminal recording](history/editor-0.1.0.cast) shows selection, search, editing, and saving. Play it with `asciinema play docs/history/editor-0.1.0.cast`. These two files show the 0.1.0 interface and are kept as a record. Current ones are `docs/editor.png` and `docs/editor.cast`.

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

External changes are checked at save time. Metadata-only changes pass after a byte comparison. A write between the final check and the rename can still be replaced without detection. Save As requires a fresh path, and files over 128 MiB are rejected. The [architecture notes](architecture.md) describe recovery, long-line behavior, syntax limits, and filesystem trade-offs.
