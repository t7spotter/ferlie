# Architecture and file safety

## Stack

Rust provides a native executable with predictable memory use and no language runtime to install. Crossterm handles terminal state and decodes input. Ratatui draws a cell-buffer diff, which keeps changes local on screen over SSH. Ropey supplies a UTF-8 rope with indexed lines, efficient local mutation, and shared snapshots. Syntect supplies bundled language definitions with a Rust regex engine.

Go can also produce a single binary. The Rust combination supplies the rope snapshots and Unicode terminal stack directly. C with ncurses offers a compact toolchain, with more application code required to safely implement editing history, Unicode segmentation, and portable file handling. A direct ANSI renderer would reduce dependencies at the cost of maintaining both terminal protocol and screen diff logic.

## Modules

| Module | Responsibility |
| --- | --- |
| `document` | Shared rope snapshots, caret and selection indexes, edit grouping and history |
| `layout` | Unicode graphemes, row wrapping, expanded tabs, and cell hit testing |
| `app`, `ui` | Actions, stable tab IDs, input routing, dialogs, and screen rendering |
| `workspace` | Editor groups and shared screen rectangles for panes and dividers |
| `files` | Lazy, bounded listings on a directory worker and visible tree state |
| `shell` | Guest PTY lifecycle, keyboard and mouse encoding, terminal grid and history |
| `disk` | UTF-8 validation, file identity, atomic replacement, permissions, and recovery |
| `terminal`, `clipboard` | Host TTY input and restoration, native and internal clipboard, OSC 52 |
| `search`, `syntax`, `config` | Literal search, visible syntax spans, and TOML preferences |

Selection uses half-open ranges of Unicode scalar indexes. Movement and display resolve grapheme boundaries. The same row layout maps caret positions and mouse cells. Scrolling moves the viewport independently of the caret. Undo snapshots share unchanged rope nodes and are bounded by count and affected text size. One large edit remains undoable even if it exceeds the normal history budget.

Search is case-sensitive and literal with wrapping in both directions. Replace All is one undo operation. The editor keeps up to 128 MiB of UTF-8 per document. Opening reads the file into memory once. Search holds a separate UTF-8 snapshot while its dialog is open. Logical lines above 1 MiB use horizontal scrolling. Long unwrapped lines that are not plain ASCII keep a position index every 1,024 graphemes, so caret movement, clicks, and horizontal scrolling start from the nearest index entry. Each edit rebuilds the index for that line in one pass. Syntax uses bounded look-back after jumping far into a document and skips unusually long lines. A multiline construct beginning outside that context may use incomplete highlighting. Edits re-highlight from the first changed line and keep the parser state of the lines above it. Matching brackets are a bounded textual check.

## Workspace

Tab IDs belong to one editor group at a time. Moving a tab changes its order or group while keeping the document, location, syntax state and view together. The same workspace rectangles inform both the painter and event router. The painter uses local editor widths for wrap, minimap and scrollbar geometry, then places those columns at the pane origin.

The folder worker records paths as OS strings and returns results through a bounded channel. A request ID ties each response to the corresponding expanded node. The shell uses the existing Unix `libc` dependency to open a controlling PTY. VT output is parsed into cells in memory and rendered through Ratatui. Clipboard, title and resize requests from a guest stay inside the emulator. [Workspace design and implementation decisions](workspace-design.md)

## Saving

- A clean save leaves an existing file alone. The BOM, mixed line endings, and final newline round-trip without normalization.
- Edited saves use a private temporary file in the same directory. The editor writes and synchronizes it, preserves mode and ownership, and attempts to preserve extended attributes and ACLs. If metadata cannot be copied, it abandons the replacement and keeps the draft intact.
- A file stamp includes device, inode, size, and change and modification times. Before writing, each save compares the file byte for byte with the text the editor last read or wrote, because coarse timestamps can leave a same-size change with an identical stamp. When only the times differ, for example after `chmod` or `touch`, identical content saves normally and keeps the new metadata. Any other difference blocks the save. Immediately before replacement the editor rechecks the resolved target and stamp. If the file last changed less than three seconds earlier, within the two-second resolution of FAT timestamps, it compares the bytes again. New documents use a no-clobber commit and follow the umask. Ferlie's own configuration, state, and recovery files stay private to the user. Save As requires a new path. Opening a file in a folder that is not writable shows a warning, because saving needs a temporary file in that folder.
- Symbolic links remain links. The editor saves to their resolved targets and checks for retargeting. Existing hard-linked files are opened read-only because atomic replacement would break the link relationship. Special files, invalid UTF-8, and files with binary control bytes are rejected.
- The replacement publishes a complete file. Readers with a descriptor for the original inode can still see the original data. The final check and the rename are separate filesystem calls. A write that lands between them, typically within microseconds, is replaced without detection. Network filesystems may provide different cache and durability semantics.
- Catchable termination signals, a closed terminal or dropped SSH connection, and recoverable editor errors restore the terminal and attempt to write a private draft per dirty tab. The editor reads input from `/dev/tty` and checks for a hang-up on each loop, so it exits even when SIGHUP is blocked. SIGKILL and machine failure can interrupt the process before cleanup. If a surviving terminal stays in raw mode, run `reset` from its shell.

## Product identity

The title bar displays **Ferlie**. Cargo defines the `ferlie` command used in command-line help, configuration paths, and recovery paths. The installer uses the same command name. The release workflow discovers the executable through Cargo metadata and uses platform-only asset names.
