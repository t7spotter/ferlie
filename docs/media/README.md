# README media

The animations in the project README are recordings of the real Ferlie binary. Nothing is mocked or simulated.

| File | Shows |
| --- | --- |
| `hero.gif` | A short tour: `ferlie .`, click a file in the tree, double-click and type, drag a tab to split, run a command in the shell while typing in the other editor, save both files |
| `mouse.gif` | Click, double-click, triple-click, drag, copy and paste, undo and redo |
| `files.gif` | Open with live path suggestions, tabs, and Save as |
| `workspace.gif` | The folder tree, dragging a tab to split the editor, editing both sides, resizing the divider, hiding the tree |
| `terminal.gif` | The shell panel: run a script, keep editing while it prints, hide and reopen it, a second shell, switching sessions |
| `find.gif` | Live search, match counts, replace all, undo |
| `look.gif` | Themes, accents, Apply, and the layout adapting to the window size |
| `ferlie-mascot.svg` | The header mascot, drawn from the sprite in `src/ui.rs` using the dark-theme brand colors |
| `crypto/*.svg` | Coin icons for the README's Donate section. See [Icon credits](#icon-credits) |
| `share/` | The same demos as MP4 video, and a social preview image. See [Sharing](#sharing) |

The screenshot `docs/editor.png` shows the workspace, and the terminal recording `docs/editor.cast` shows a single-file edit. Play the recording with `asciinema play docs/editor.cast`. The 0.1.0 versions are kept in `docs/history/` because the verification report refers to them.

## How they are made

1. `tools/record.sh` starts a private X display with Xvfb and runs `tools/scenes.py`.
2. Each scene launches xterm with a throwaway `HOME`, so every take starts from the default settings. `FERLIE_NO_UPDATE_CHECK=1` keeps the footer free of update notices. `SHELL` is set to bash, so the integrated terminal shows the same plain prompt in every take. The `hero`, `workspace`, `terminal`, and `screenshot` scenes use a 104 by 28 window so two editors, the tree, and the terminal fit. The others use 96 by 26.
3. `tools/recorder.py` sends real X11 mouse and keyboard events with xdotool and records the xterm window with ffmpeg. It also logs the pointer path, click times, and captions.
4. `tools/render.py` draws a larger pointer and a ring at each click from that log, adds the caption strip, fades the end into the first frame so the loop has no jump, and encodes the GIF with ffmpeg and gifsicle.

The terminal pixels come straight from the recording. The pointer, click rings, and captions are added afterward, because xterm's own pointer is small and the editor cannot draw captions.

`tools/cast.py` records the asciicast from a real PTY session, `tools/social.py` builds the social preview from the screenshot, and `tools/fixtures.py` holds the files the scenes edit. They are invented, and the credentials in them are placeholders. `check.sh` is a harmless script that prints a few steps a second apart, so the terminal scenes can show output arriving while you edit.

## Re-recording

```sh
docs/media/tools/record.sh            # every scene, including the screenshot, and the MP4 files
docs/media/tools/record.sh find look  # selected scenes
```

The script builds `target/release/ferlie` when it is missing. Set `FERLIE_BIN` to record another binary. It needs `Xvfb`, `xterm`, `xdotool`, `ffmpeg`, and `gifsicle`, plus Python 3 with Pillow and numpy and the JetBrains Mono font. Intermediate files go to `$TMPDIR/ferlie-media`. Rebuild the other assets from the repository root:

```sh
(cd docs/media/tools && python3 cast.py ../../editor.cast)
python3 docs/media/tools/social.py docs/media/share/social-preview.png
```

## Recorded with

Ferlie 0.8.2 plus the workspace changes, built from source, xterm 390, ffmpeg 6.1.1, gifsicle 1.94, xdotool 3.20160805, JetBrains Mono, and Python 3.12 with Pillow 10.2, on Ubuntu 24.04 (Linux x86_64). The terminal is 96 by 26 cells, or 104 by 28 for the workspace scenes, at 12 pt in the default dark theme with the teal accent.

## Updating a scene

Scenes live in `tools/scenes.py`. Positions are given as screen cells, so a layout change in the editor can move a click target. Re-run the scene and check the result frame by frame. The interface constants and helpers near the top of the file (`MENU`, `FIND_REPLACE_ALL`, `APPEARANCE_APPLY`, `tab_cells`, `header_buttons`) are the ones most likely to need an update. Tab labels reserve room for the unsaved marker, and the tree starts at row 4 with one row per entry, so opening a folder shifts the rows below it. Set `FERLIE_SNAP=DIR` to save a still at each `snap()` call while debugging a scene.

## Sharing

These files are part of the MIT-licensed repository, so use them freely when you write about Ferlie. They are small enough to upload anywhere.

| Use | File |
| --- | --- |
| Reddit, X, Mastodon, chat | `share/hero.mp4`, a 22 second tour. It plays as a video and does not loop. Use `hero.gif` where only GIFs autoplay |
| One feature at a time | `share/mouse.mp4`, `files.mp4`, `workspace.mp4`, `terminal.mp4`, `find.mp4`, `look.mp4`, or the matching GIFs |
| Link preview and posts | `share/social-preview.png`, 1280 by 640 |

GitHub does not set a repository's social preview from a file. Upload `share/social-preview.png` once under Settings, then Social preview.

A short post that works as a starting point:

> Ferlie is a mouse-friendly terminal text editor for Linux and macOS. Click, drag, copy, paste, undo. No modes to learn. Open a folder, split two files side by side, and run a shell in a panel when you want to. Written in Rust, one standalone binary.
>
> `curl -fsSL https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh | sh`
>
> https://github.com/t7spotter/ferlie

## Icon credits

The coin icons in `crypto/` come from [cryptocurrency-icons](https://github.com/spothq/cryptocurrency-icons), released under CC0. Bitcoin, BNB, Tron, and Tether are trademarks of their owners. The icons only identify the assets and networks the README names.
