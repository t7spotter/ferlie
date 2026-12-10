# Project principles

- Keep editing modeless, with immediate mouse and keyboard interaction and a small set of discoverable commands.
- Use the Ropey document indexes for edits and a shared view layout for rendering, cursor movement, and mouse hit testing. Keep file operations separate from UI state.
- Preserve file bytes and metadata where feasible. Detect conflicting changes before replacement. Treat read-only, binary, and special files conservatively.
- Support headless and SSH use. Optional integrations must degrade gracefully and report what happened.
- Keep the binary standalone. Keep the installation user-local and dependencies focused.
- Run formatting, Clippy, unit tests, PTY tests, and installer tests for release changes. Record the platforms and terminal combinations actually tested.
- Use Ferlie for the product and `ferlie` for the command. Cargo defines the command and version. Release assets use platform-only names.
- Publish or push only with explicit authorization.
