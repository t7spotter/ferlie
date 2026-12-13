# Ferlie workspace design

Implemented on top of Ferlie 0.8.2. This document records the interactions, the reasons for the layout and ownership choices, and the acceptance scenarios. The local verification report records the environments and measurements. [Verification report](verification.md#workspace-development-build)

## Implementation decisions

- A tab's ID stays stable across reorder, split, move and join. The tab owns its Ropey document, syntax cache, saved location and view. Opening an already-open location resolves its target before reading file contents, which keeps the current draft and avoids reading the file a second time.
- The Files worker enumerates at most 4,096 entries per directory and displays a truncation row when that limit is reached. The expanded tree holds up to 32,768 cached entries. Collapsing a folder releases its listing and descendants. **Refresh** starts a fresh root listing. Saving a new file refreshes its expanded parent. While Files is open, a bounded background sweep checks expanded directory metadata about every 750 ms and lists directories whose stamps changed. Existing rows stay visible during the check.
- A session can hold four guest shells, each with a 2,000-row scrollback and a 1 MiB pending-input limit. The limit covers running and exited sessions, so the **End** control can free a slot. The UI drains at most 16 KiB per shell per loop and waits about 16 ms for outer input while a listing or PTY is active. The closed-panel startup path has neither a directory worker nor a guest PTY.
- Guest PTYs use Unix `libc`. `vt100` 0.18.1 handles cell state, scrollback and terminal modes, including alternate screen and mouse encoding. Ferlie replies to device attributes and cursor or status queries through emulator callbacks. Clipboard and other host-level requests remain within the emulator. Building `vt100` with its standard-library feature disabled keeps the underlying parser's OSC input bounded.
- Ratatui 0.29 pinned a Unicode width version incompatible with the scrollback-safe `vt100` release. Ratatui 0.30.2 and its separate backend allow Ferlie to retain Crossterm 0.28. The host backend remembers the cursor that Ferlie set, so a clear or resize works even when an outer PTY cannot answer cursor-position queries.
- At narrow widths, Files is shown as a picker while it has focus. Below the height needed for a docked terminal, a focused shell uses the whole work area. In both cases the tab groups and panel settings survive a resize. The file tree and terminal use Ferlie's existing theme and the menu stays reachable through F10.
- A docked panel's title and divider start the same resize gesture. The pointer's offset from the divider remains fixed until release, even if a resize or another redraw occurs. The workspace uses the final release position for terminals that coalesce drag reports.
- The tree and terminal history use the editor scrollbar's thumb sizing and click mapping. Each panel keeps a right-hand column for its own scrollbar. The terminal grid keeps a stable width as history accumulates, and the shell receives mouse events only from its grid.

## What it should feel like

Open two files, drag one tab to the right edge, and read both at once. Click **Files** to browse the folder. Click **Terminal**, type a command, and click back into the code while it runs. Coming back months later should require recognizing those labels and knowing how to click. The existing editor should still open directly into text when launched with a file.

Example wide layout, with both optional panels open. The bullets mark unsaved edits. Brackets indicate clickable labels in this sketch.

```text
Ferlie   File  Edit  View  Help                              [Files] [Terminal]
Files    [Folder…] [Hide] │ main.rs ●  ×   lib.rs ×     │ tests.rs ×
▾ project                 │  8  fn main() {             │  1  #[test]
  ▾ src                   │  9      run();              │  2  fn starts() {
      lib.rs              │ 10  }                       │  3      // …
      main.rs             │                             │
  ▸ tests                 │                             │
    Cargo.toml            │                             │
──────────────────────────────────────────────────────────────────────────────
Terminal   [Shell 1 ▾] [New]                                      [End] [Hide]
$ cargo test
running 4 tests
test starts ... ok
──────────────────────────────────────────────────────────────────────────────
 Saved main.rs                                              existing footer
```

Keep the existing header, menus, theme, footer and monochrome support. Place the two panel toggles in the header when they fit and always in **View**. Give the focused region a text or border marker that also works in monochrome. Show the hardware cursor only at the input destination. The tree and terminal start closed for file launches. Shell creation, tree enumeration and extra layout work start on demand.

## Tabs and two editor groups

| Gesture | Result |
| --- | --- |
| Click a tab label | Select it and focus its editor. Click its separate × target to use the current close flow. |
| Drag a label along its tab strip | Show an insertion mark before or after a tab. Release to reorder. |
| Drag to the left or right outer quarter of the sole editor body | Preview the prospective half with a border and “Split left” or “Split right”. Release to move the tab into that half. The other tabs stay together. |
| Drop on the other group's tab strip or body | Insert at the marked slot, or append on a body drop. Focus the moved tab. An emptied source group collapses. |
| Click or drag inside document text | Focus that editor and place the caret or select text on the same gesture, including the first click into an inactive group. |
| Drag the divider | Resize both columns, clamped to their minimums. A wheel event scrolls the region under the pointer while preserving keyboard focus. |

Use one or two side-by-side groups. Each open tab belongs to one group. This covers comparing files while preserving one owner for every draft, undo history, disk location and recovery record. Splitting the only tab places a clean Untitled tab on the vacated side, ready for opening the next file there. Opening into a group replaces its sole pristine Untitled. Closing the last tab in the whole workspace returns to today's blank editor. Opening an already-open target from either group or the tree focuses its existing tab, including unsaved edits.

A press on the tab label activates that document immediately. A press on × closes a clean tab or opens the save confirmation for a dirty tab. Reserve space for the dirty marker so editing leaves tab controls in place. Start a drag only when a held-button motion report travels at least two cells in either axis. While dragging, the footer names the prospective action. Esc, resize, a superseding press or an invalid drop cancels the move. Commit once on release. Keep text selection, scrollbar and minimap interactions scoped to the pane that owns the press. The terminal input loop currently ignores unpressed pointer movement, so discovery and feedback must work with clicks and held-button reports.

Give **View** a clearly named **Move tab to right split** action (also **Move tab to left split** when there is one group). With two groups show **Move tab to other group**, **Focus other group** and **Join groups**. Join preserves order, left group then right group, and retains the selected document. Offer **Move tab left/right** for reordering within a strip. Existing next/previous and numbered tab commands address the focused editor group. Overflow arrows remain clickable per strip. Two groups always show a strip per visible group, even with one tab each. In a single group keep today's one-file header and expose the split action in View. On first creating a second tab, a brief status hint can say “Drag a tab to an edge to split”.

## Files

* **Root.** For a file launch, initialize the root path from the first file's parent. For plain `ferlie`, use the launch directory. Support `ferlie DIRECTORY` as a folder launch with Files visible and an Untitled editor. Keep the existing multiple-file and `+LINE:COLUMN` invocations. For the first version accept a directory as the sole positional operand, with a specific usage message for mixed directory/file operands or a line position on a folder. A missing file path still opens a new document.
* **Navigation.** Click anywhere on a folder row to expand or collapse it. Click a file once to open it in the last active editor group and focus the text. In the tree, Up/Down select, Right expands or enters, Left collapses or goes to the parent, Enter activates, and Esc returns to editing. Keep the selection and scroll position when hiding Files. Distinguish the selected row from the active document. Sort folders first, then names in stable order. Show dotfiles and dot folders by default. Provide **Hide dotfiles** and **Refresh** in the Files header menu.
* **Change folder.** The **Folder…** control and **File → Open folder…** use a folder picker with path completion. Validate the directory before switching, discard the previous tree cache on success and preserve all open tabs. The process working directory stays fixed so relative paths in existing file dialogs keep their meaning.
* **I/O.** Read just the root and directories explicitly expanded. Use a bounded directory work queue off the UI thread, tag results with root/request generations and ignore obsolete responses. Cache expanded listings, release collapsed subtrees under a memory budget, and paint only visible rows. Bound individual listings too, with an explicit “Show more” or truncation row on exceptionally large directories. Preserve the underlying OS path separately from its sanitized cell label. Mark symlinks, route file links through the normal guarded open path, and treat directory links as leaves to avoid traversal loops. Show an unreadable or vanished directory in place with a retry action. Refresh the relevant visible parent after a successful new-file save or Save As. The worker checks expanded directory stamps and updates their cached listings after external changes. Manual refresh reads the root immediately. This keeps idle SSH sessions free of recursive scans and watchers.

## Integrated terminal

**Terminal** opens a bottom panel spanning the workspace and focuses a real interactive shell. Start in the current Files root, including the initial root when Files is hidden. Launch the user's executable shell directly from the account environment, with an interactive system shell fallback and a visible status if startup fails. On SSH this shell runs on the machine running Ferlie. A later folder or tab change leaves existing shells in their own working directories. Users run saved code by typing their usual command, such as `cargo test`. The editor never needs to infer a language, save a draft automatically, or interpolate a filename into a command.

**Hide** returns to the editor and keeps the shell, foreground job and output alive. Opening Terminal again returns to the same session. **New** starts another shell on demand, so a user can leave a server running and use a second prompt. A compact session picker shows names and running/exited state. **End** confirms ending a live session. Natural exit retains the last screen, exit status, and a **New** action. Ending an exited session just dismisses it. Keep the existing editor quit flow for dirty tabs. When shells are live, ask once whether to end them and quit or return. Defer disposal of dirty tabs and shell termination until all quit decisions succeed. Cancel or a failed save leaves the workspace usable.

| Input destination | Routing |
| --- | --- |
| Editor | Existing keybindings and bracketed paste. Clicking another region takes effect immediately. |
| Shell | Forward text, arrows, Tab, Esc, Enter and control keys including Ctrl+C, Ctrl+D, Ctrl+Z and Ctrl+S to the child using its terminal modes. Deliver host paste as one paste event, wrapping it when the child requests bracketed paste. |
| Ferlie chrome | Clicking a tab, panel control, menu or editor reaches Ferlie. Ctrl+B toggles Files and Ctrl+J toggles Terminal, including while a shell is focused. F10 opens the menu for keyboard navigation. Guest Enter submits commands. |
| Menu or dialog | It owns input until dismissed. Return to the previous valid region. Incoming terminal output cannot steal focus or dismiss a prompt. |

When the child enables mouse reporting, translate pointer coordinates into its local grid and forward events inside that grid. Otherwise the wheel scrolls bounded session history and a drag selects terminal text for a visible **Copy** action using Ferlie's clipboard. **Paste** in the terminal panel menu uses that same clipboard and the shell input route. While reading earlier output, keep the viewport anchored until the user returns to the bottom. Keep terminal controls outside the child grid so interactive programs cannot take them over.

Use a child pseudoterminal (PTY) with a controlling terminal, foreground process group and piped-through PTY input/output. Implement the guest in a module separate from the host TTY guard in `src/terminal.rs`. Prefer a small maintained VT screen emulator and a Unix PTY wrapper compatible with the project's declared Rust version and release targets. Validate candidates with a shell, a full-screen application, Cargo feature tree and release binary size before settling on dependencies. Use the existing Unix facilities where they remove a dependency cleanly. Record the choice and measurements in this document. Keep installation a single binary.

Parse output incrementally into a bounded cell grid and scrollback (initial budget 2,000 lines per session). Handle cursor motions, erase, color, wide glyphs, alternate screen, application cursor keys, resize and required terminal queries. Advertise a guest TERM appropriate to the supported behavior. Draw cells through Ratatui. Child escape strings stay within the emulator, including clipboard, title and host-mode controls. Cap pending bytes per session and apply backpressure without dropping arbitrary bytes from an escape or UTF-8 sequence. Drain hidden sessions too. Coalesce redraws, give input a turn between chunks, and wake for visible output even when the user types nothing. A silent or unopened shell should cost no extra repaint loop. Send window size updates after divider and host resizes. Keep a valid last grid size while hidden.

On termination, close owned PTYs, handle the shell and its attached foreground job, reap direct children and bound cleanup waits. Preserve the host raw-mode restoration and dirty-draft recovery paths on error, catchable signal, panic and SSH hangup. Prevent child descriptor inheritance of the host TTY and unrelated sessions. Test an interactive job and a pipeline during teardown. Deliberately detached processes retain normal Unix semantics.

## Layout and implementation seams

1. **Keep the Tab payload.** In `src/app.rs`, `Tab` already owns `Document`, `Location`, `View` and `Syntax`. Store those once under a stable tab ID. Groups need only ordered IDs and a selected ID. Keep the last active editor group separate from keyboard focus. Target pending close, Save As, search origin, drag capture and clickable hits by stable ID. Iterate all tabs exactly once for quit and recovery. Preserve the target-equivalence rule in `disk::Location::same_target`.
2. **Compute rectangles once.** Today `App::prepare` and `Geometry::new` describe one full screen. Compute global chrome, panel rectangles, per-group strips and editor body rectangles in a workspace layout. Pass local dimensions to each tab's existing `View`; translate screen coordinates at one boundary. Use the same result for draw, hit detection, wrap, caret reveal, gutter, scrollbar, minimap, divider and drop preview. Scope search highlights and the search dialog's reveal adjustment to its document. Keep the host resize check tied to outer dimensions. Preserve the right-to-left row repaint in `src/terminal/paint.rs`.
3. **Fit the active task first.** Start Files at roughly 24 columns, splits at equal width and Terminal at one third of available height. Drag the Files and Terminal titles or their marked dividers to resize. Budget at least 24 columns per visible editor group, 16 for a docked tree, 4 editor body rows and 3 terminal body rows plus controls when docked. Account for separators and chrome first. Collapse the mascot before sacrificing text. If too narrow, offer Files as a temporary full-width picker and show the selected editor group with **Focus other group** still available. If too short for a docked terminal, show it as a full-area panel with **Hide** to return. Remember requested visibility, proportions and both groups across shrink/grow. At tiny sizes clip labels, suppress zero-area hits and keep keyboard navigation valid.
4. **Route by owner.** Extend the existing actions, menu dispatch, modal overlay and hit registry. Draw overlays last and give them first refusal of key, paste and pointer events. Then resolve captured drags, chrome hits and region-local input. Keep search and selection state away from terminal/grid input. Give each visible editor its own prepared geometry and viewport. An idle pane must retain its independent scroll position while typing, switching panels or receiving shell output.
5. **Keep I/O off the drawing path.** Reuse the disk open/save and private recovery functions for every editor entry point. Keep directory reading separate from tree presentation and shell lifecycle separate from its panel. The existing `Session::drive` polls host input with an idle timeout and checks for a lost TTY. Integrate child output and directory completions with wakeups or a bounded active-work wait, preserving resize, hangup and idle behavior. Avoid a dependency on an external multiplexer or a desktop session.

## Implementation order and acceptance

Build in these increments and keep each one runnable through the normal `ferlie` command.

| Increment | Demonstration and regression check |
| --- | --- |
| Stable tabs and groups | Open three files, dirty one, reorder, split, move back and join. Check selection, undo, horizontal/vertical scroll, file identity, same-target reopen and exactly one recovery draft per dirty file. Close a background dirty tab, cancel, then Save As and confirm the intended file and active tab. |
| Mouse layout and fallback | With two files open use only the mouse to split, edit both panes, resize and join. Repeat via menus with capture disabled. Test a cancelled drop, tab overflow, monochrome focus, Persian text, wide graphemes, wrapped rows and minimap hits in the right pane. Shrink to 1 × 1 and grow back with groups intact. |
| Files | Launch a folder, expand a nested folder, open a file, reopen a dirty target from another group, switch roots, refresh and recover from a permission error. Exercise hidden files, directory symlink cycles, special files, slow listings, huge directories and a stale result after root change. |
| Terminal | In a real nested PTY verify `test -t 0`, interactive line editing, Ctrl+C interrupt, bracketed paste, Unicode, colors, alternate screen, local mouse coordinates and `stty size` after resize. Run a delayed command, edit and save in both panes, hide the terminal and return to see its completion. Run two shells concurrently. Confirm bounded output, responsive typing and idle redraw behavior. |
| Integration and exit | From Files open source and test files, split by dragging, save, run the tests in Terminal and keep editing during output. Exercise Cancel on quit with dirty tabs and live shells, an exited shell, failed spawn and forced host PTY hangup with a foreground child. Verify draft count, terminal restoration and child cleanup. |

Use Rust tests for state transitions and rectangle boundaries, Ratatui buffer tests for painting and hit alignment, and `tests/pty_editor.py` for gestures, routing and process lifecycle. Compare same-machine release runs of `tests/benchmark.py` before and after for first frame, memory, typing and idle CPU with the panels closed. Also measure size delta, a large expanded directory, and editor latency under sustained shell output. Investigate regressions against the measured baseline and record trade-offs.

Run the repository formatting, locked Clippy, unit, build, PTY and installer checks, and check the Cargo-declared minimum Rust version. Exercise tmux and SSH hangup where available. Update README, help and compatibility text to match the delivered interactions. Record exact platforms, terminal combinations, measurements and skips in `docs/verification.md`. Update this design with implemented decisions and the reason for any deviation.
