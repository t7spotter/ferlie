use crate::{
    appearance::{self, Setting},
    clipboard::Clipboard,
    config::Config,
    disk::{self, Location},
    document::{has_binary_control, Document, Edit, Selection, MAX_TEXT_BYTES},
    files::{Files, RowKind},
    layout::{Geometry, Row, Scrollbar, View},
    path_completion::{self, Completion},
    search::Search,
    shell::Shells,
    syntax::Syntax,
    workspace::{Divider, Focus, Group, Panel, TabId, Workspace},
};
use crossterm::event::{
    KeyCode, KeyEvent, KeyEventState, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use ropey::Rope;
use std::{
    borrow::Cow,
    collections::BTreeMap,
    io,
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const TAB_MODIFIER: KeyModifiers = if cfg!(target_os = "macos") {
    KeyModifiers::CONTROL
} else {
    KeyModifiers::ALT
};

pub const NUMBERED_TAB_KEYS: &str = if cfg!(target_os = "macos") {
    "Ctrl+1–9, Ctrl+0"
} else {
    "Alt+1–9, Alt+0"
};

pub struct Tab {
    pub doc: Document,
    pub location: Option<Location>,
    pub view: View,
    pub syntax: Syntax,
    pub geo: Geometry,
}

impl Tab {
    fn new(doc: Document, location: Option<Location>) -> Self {
        Self {
            doc,
            location,
            view: View::default(),
            syntax: Syntax::default(),
            geo: Geometry::new(0, 0, 1, false, false, false),
        }
    }

    fn blank() -> Self {
        Self::new(Document::new(Rope::new(), false, false), None)
    }

    pub fn name(&self) -> String {
        self.location
            .as_ref()
            .and_then(|location| location.display.file_name())
            .map_or_else(
                || "Untitled".into(),
                |name| name.to_string_lossy().into_owned(),
            )
    }
    pub fn read_only(&self) -> bool {
        self.location
            .as_ref()
            .is_some_and(|location| location.read_only)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    FileMenu,
    EditMenu,
    ViewMenu,
    Help,
    CloseDialog,
    HelpUp,
    HelpDown,
    New,
    Open,
    Save,
    SaveAs,
    CloseTab,
    CloseTabAt(usize),
    Quit,
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    SelectAll,
    Find,
    Replace,
    Goto,
    Numbers,
    Wrap,
    Mouse,
    Syntax,
    Minimap,
    Appearance,
    AppearanceFocus(usize),
    AppearanceChange(usize, bool),
    AppearanceFinish(usize),
    Tab(TabId),
    Split(bool),
    MoveOtherGroup,
    OtherGroup,
    JoinGroups,
    Reorder(bool),
    FocusEditor,
    Files,
    FilesMenu,
    FileRow(usize),
    Folder,
    RefreshFiles,
    HideDotfiles,
    Terminal,
    ShellNew,
    ShellMenu,
    SelectShell(usize),
    ShellEnd,
    ShellCopy,
    ShellPaste,
    GroupTab(usize, bool),
    PrevTab,
    NextTab,
    Field(usize, usize),
    CompletePath(usize),
    Submit(usize),
    Confirm(usize),
}

pub const FILE_MENU: &[(&str, &str, Action)] = &[
    ("New tab", "", Action::New),
    ("Open…", "Ctrl+O", Action::Open),
    ("Save", "Ctrl+S", Action::Save),
    ("Save as…", "", Action::SaveAs),
    ("Close tab", "", Action::CloseTab),
    ("Quit", "Ctrl+Q", Action::Quit),
    ("Open folder…", "", Action::Folder),
];

pub const EDIT_MENU: &[(&str, &str, Action)] = &[
    ("Undo", "Ctrl+Z", Action::Undo),
    ("Redo", "Ctrl+Y", Action::Redo),
    ("Cut", "Ctrl+X", Action::Cut),
    ("Copy", "Ctrl+C", Action::Copy),
    ("Paste", "Ctrl+V", Action::Paste),
    ("Select all", "Ctrl+A", Action::SelectAll),
    ("Find…", "Ctrl+F", Action::Find),
    ("Find and replace…", "F4", Action::Replace),
    ("Go to line…", "Ctrl+G", Action::Goto),
];

pub const VIEW_MENU: &[(&str, &str, Action)] = &[
    ("Appearance…", "F6", Action::Appearance),
    ("Line numbers", "", Action::Numbers),
    ("Word wrap", "", Action::Wrap),
    ("Mouse capture", "F2", Action::Mouse),
    ("Syntax colors", "", Action::Syntax),
    ("Minimap", "", Action::Minimap),
    ("Files", "Ctrl+B", Action::Files),
    ("Terminal", "Ctrl+J", Action::Terminal),
    ("Focus editor", "", Action::FocusEditor),
    ("Move tab to right split", "", Action::Split(true)),
    ("Move tab to left split", "", Action::Split(false)),
    ("Move tab to other group", "", Action::MoveOtherGroup),
    ("Focus other group", "", Action::OtherGroup),
    ("Join groups", "", Action::JoinGroups),
    ("Move tab left", "", Action::Reorder(false)),
    ("Move tab right", "", Action::Reorder(true)),
    ("New shell", "", Action::ShellNew),
    ("Switch shell…", "", Action::ShellMenu),
    ("End shell", "", Action::ShellEnd),
    ("Copy terminal selection", "", Action::ShellCopy),
    ("Paste into terminal", "", Action::ShellPaste),
    ("Refresh files", "", Action::RefreshFiles),
    ("Hide dotfiles", "", Action::HideDotfiles),
];

const FILES_MENU: &[(&str, &str, Action)] = &[
    ("Open folder…", "", Action::Folder),
    ("Refresh", "", Action::RefreshFiles),
    ("Hide dotfiles", "", Action::HideDotfiles),
    ("Hide files", "Ctrl+B", Action::Files),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    View,
    Files,
    Shells,
}

pub type MenuEntry = (Cow<'static, str>, &'static str, Action);

impl Menu {
    pub fn entries(self, split: bool, shells: &Shells) -> Vec<MenuEntry> {
        let entries = match self {
            Self::File => FILE_MENU,
            Self::Edit => EDIT_MENU,
            Self::View => VIEW_MENU,
            Self::Files => FILES_MENU,
            Self::Shells => {
                return shells
                    .sessions
                    .iter()
                    .enumerate()
                    .map(|(index, shell)| {
                        let marker = if index == shells.selected {
                            "✓ "
                        } else {
                            "  "
                        };
                        let status = if shell.running() { "" } else { " · Exited" };
                        let label = format!("{marker}Shell {}{status}", shell.number);
                        (label.into(), "", Action::SelectShell(index))
                    })
                    .chain(std::iter::once(("New shell".into(), "", Action::ShellNew)))
                    .collect();
            }
        };
        entries
            .iter()
            .filter(|&&(_, _, action)| match action {
                Action::Split(_) => !split,
                Action::MoveOtherGroup | Action::OtherGroup | Action::JoinGroups => split,
                _ => true,
            })
            .map(|&(label, shortcut, action)| (Cow::Borrowed(label), shortcut, action))
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    Stay,
    Close(TabId),
    Quit,
    QuitShells,
    EndShell(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    Open,
    Folder,
    SaveAs(Pending),
    Goto,
    Find,
    Replace,
}

impl PromptKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Open => "Open file",
            Self::Folder => "Open folder",
            Self::SaveAs(_) => "Save as",
            Self::Goto => "Go to line · line or line:column",
            Self::Find => "Find",
            Self::Replace => "Find and replace",
        }
    }
    /// Field labels. A single field is described by the title instead.
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Open | Self::Folder | Self::SaveAs(_) => &["Path"],
            Self::Goto => &["Line"],
            Self::Find => &["Find"],
            Self::Replace => &["Find", "Replace"],
        }
    }
    /// The button Enter activates while a field has focus.
    pub fn default_button(self) -> usize {
        usize::from(self == Self::Replace)
    }
    /// A quiet hint for the last row when there is nothing else to say.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Find => "Enter next · Shift+Enter previous",
            Self::Replace => "Enter replaces and finds the next · Tab to buttons",
            _ => "",
        }
    }
    pub fn buttons(self) -> &'static [&'static str] {
        match self {
            Self::Open | Self::Folder => &["Open"],
            Self::SaveAs(_) => &["Save"],
            Self::Goto => &["Go"],
            Self::Find => &["Next", "Previous"],
            Self::Replace => &["Next", "Replace", "Replace all"],
        }
    }
    pub fn search(self) -> bool {
        matches!(self, Self::Find | Self::Replace)
    }

    fn path(self) -> bool {
        matches!(self, Self::Open | Self::Folder | Self::SaveAs(_))
    }
}

#[derive(Default)]
pub struct Field {
    pub text: String,
    pub cursor: usize,
    pub all: bool,
}

impl Field {
    fn insert(&mut self, value: &str) {
        if self.all {
            self.text.clear();
            self.cursor = 0;
            self.all = false;
        }
        let value: String = value.chars().filter(|ch| !ch.is_control()).collect();
        self.text.insert_str(self.cursor, &value);
        self.cursor += value.len();
        self.finish_grapheme();
    }

    fn finish_grapheme(&mut self) {
        if let Some((start, _)) = self
            .text
            .grapheme_indices(true)
            .find(|&(i, g)| i < self.cursor && self.cursor < i + g.len())
        {
            self.cursor = start
                + self.text[start..]
                    .graphemes(true)
                    .next()
                    .map_or(0, str::len);
        }
    }

    fn edit(&mut self, key: KeyEvent, clipboard: &mut Clipboard) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let previous = self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(p, _)| p);
        let next = self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len);
        match key.code {
            KeyCode::Char('a') if ctrl => self.all = true,
            KeyCode::Char('v') if ctrl => {
                if let Some((text, _)) = clipboard.paste() {
                    self.insert(&text);
                    return true;
                }
            }
            KeyCode::Char(ch)
                if !ctrl && !key.modifiers.contains(KeyModifiers::ALT) && !ch.is_control() =>
            {
                self.insert(ch.encode_utf8(&mut [0; 4]));
                return true;
            }
            KeyCode::Backspace | KeyCode::Delete => {
                if self.all {
                    self.text.clear();
                    self.cursor = 0;
                    self.all = false;
                } else if key.code == KeyCode::Backspace {
                    self.text.replace_range(previous..self.cursor, "");
                    self.cursor = previous;
                } else {
                    self.text.replace_range(self.cursor..next, "");
                }
                return true;
            }
            KeyCode::Left => {
                self.cursor = if self.all { 0 } else { previous };
                self.all = false;
            }
            KeyCode::Right => {
                self.cursor = if self.all { self.text.len() } else { next };
                self.all = false;
            }
            KeyCode::Home => {
                self.cursor = 0;
                self.all = false;
            }
            KeyCode::End => {
                self.cursor = self.text.len();
                self.all = false;
            }
            _ => {}
        }
        false
    }
}

pub struct Prompt {
    pub kind: PromptKind,
    pub fields: [Field; 2],
    pub focus: usize,
    origin: Selection,
    pub error: Option<String>,
    /// A neutral result such as "Wrapped to top" or "Replaced 3 matches".
    pub note: Option<String>,
    /// The match position, such as "3 of 41".
    pub count: Option<String>,
    pub completion: Option<Completion>,
}

impl Prompt {
    fn refresh_paths(&mut self) {
        if let Some(completion) = &mut self.completion {
            let field = &self.fields[0];
            let (text, cursor) = if field.all {
                ("", 0)
            } else {
                (field.text.as_str(), field.cursor)
            };
            completion.refresh(
                text,
                cursor,
                matches!(self.kind, PromptKind::Folder | PromptKind::SaveAs(_)),
            );
        }
    }

    fn complete_path(&mut self, index: usize) -> bool {
        let Some(completion) = &self.completion else {
            return false;
        };
        let field = &mut self.fields[0];
        if !completion.accept(index, &mut field.text, &mut field.cursor) {
            return false;
        }
        field.finish_grapheme();
        field.all = false;
        self.focus = 0;
        self.error = None;
        self.refresh_paths();
        true
    }

    fn completion_key(&mut self, key: KeyEvent) -> bool {
        let Some(completion) = self.completion.as_mut().filter(|_| self.focus == 0) else {
            return false;
        };
        match key.code {
            KeyCode::Up | KeyCode::Down if !completion.choices.is_empty() => {
                completion.move_selection(if key.code == KeyCode::Up { -1 } else { 1 });
                true
            }
            KeyCode::Tab if key.modifiers.is_empty() => {
                let field = &self.fields[0];
                let index = completion
                    .selected_or_exact_directory(&field.text, field.cursor)
                    .unwrap_or(0);
                self.complete_path(index)
            }
            KeyCode::Enter => {
                let field = &self.fields[0];
                if self.kind == PromptKind::Folder && completion.selected.is_none() {
                    return false;
                }
                if let Some(index) =
                    completion.selected_or_exact_directory(&field.text, field.cursor)
                {
                    return self.complete_path(index);
                }
                if field.text.ends_with('/') {
                    self.error = Some("Enter a filename after the slash".into());
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}

// One overlay exists at a time, so boxing the larger prompt would save nothing.
#[allow(clippy::large_enum_variant)]
pub enum Overlay {
    Menu {
        kind: Menu,
        index: usize,
        offset: usize,
    },
    Help {
        offset: usize,
    },
    Appearance(appearance::Editor),
    Prompt(Prompt),
    Confirm {
        pending: Pending,
        index: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Info,
    Success,
    Warning,
}

/// A one-line footer message. Its tone, not its length, decides how it looks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Status {
    pub tone: Tone,
    pub text: String,
}

impl Status {
    pub fn info(text: impl Into<String>) -> Self {
        Self {
            tone: Tone::Info,
            text: text.into(),
        }
    }
    pub fn success(text: impl Into<String>) -> Self {
        Self {
            tone: Tone::Success,
            text: text.into(),
        }
    }
    pub fn warning(text: impl Into<String>) -> Self {
        Self {
            tone: Tone::Warning,
            text: text.into(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Hit {
    pub area: ratatui::layout::Rect,
    pub action: Action,
}

#[derive(Clone, Copy)]
enum Drag {
    Character(usize),
    Word(usize, usize),
    Line(usize, usize),
    Scrollbar { grab: usize, row: usize },
}

#[derive(Clone, Copy)]
enum WorkspaceDrag {
    Divider {
        divider: Divider,
        grab: i32,
    },
    Scrollbar {
        panel: Panel,
        grab: usize,
        row: usize,
    },
}

#[derive(Clone, Copy)]
enum Drop {
    Split(bool),
    Move(usize, Option<TabId>),
}

#[derive(Clone, Copy)]
pub struct DropTarget {
    action: Drop,
    pub marker: ratatui::layout::Rect,
}

#[derive(Clone, Copy)]
pub struct TabDrag {
    id: TabId,
    start: (u16, u16),
    moved: bool,
    pub target: Option<DropTarget>,
}

pub struct App {
    pub tabs: BTreeMap<TabId, Tab>,
    next_tab: TabId,
    pub workspace: Workspace,
    pub files: Files,
    pub shells: Shells,
    pub tab_drag: Option<TabDrag>,
    shell_press: Option<MouseButton>,
    workspace_drag: Option<WorkspaceDrag>,
    pub active: usize,
    pub config: Config,
    pub status: Option<Status>,
    pub overlay: Option<Overlay>,
    pub search: Search,
    pub geo: Geometry,
    pub hits: Vec<Hit>,
    pub overlay_area: Option<ratatui::layout::Rect>,
    pub exiting: bool,
    pub reveal: bool,
    clipboard: Clipboard,
    drag: Option<Drag>,
    click: Option<(Instant, usize, usize, u8)>,
}

impl App {
    pub fn new(paths: Vec<PathBuf>, position: Option<(usize, usize)>) -> Result<Self> {
        let (config, status) = Config::load();
        Self::with_config(paths, position, config, status)
    }

    pub fn with_config(
        paths: Vec<PathBuf>,
        position: Option<(usize, usize)>,
        config: Config,
        status: Option<String>,
    ) -> Result<Self> {
        let mut app = Self {
            tabs: BTreeMap::new(),
            next_tab: 0,
            workspace: Workspace::default(),
            files: Files::default(),
            shells: Shells::default(),
            tab_drag: None,
            shell_press: None,
            workspace_drag: None,
            active: 0,
            config,
            status: status.map(Status::warning),
            overlay: None,
            search: Search::default(),
            geo: Geometry::new(1, 1, 1, false, false, false),
            hits: Vec::new(),
            overlay_area: None,
            exiting: false,
            reveal: true,
            clipboard: Clipboard::default(),
            drag: None,
            click: None,
        };
        let folder = paths.iter().find(|path| path.is_dir());
        if let Some(folder) = folder {
            if paths.len() != 1 || position.is_some() {
                return Err("Supply a folder by itself, or supply files with an optional starting position.".into());
            }
            app.files.visible = true;
            app.files.open_root(std::fs::canonicalize(folder)?);
        } else {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            app.files.root = paths
                .first()
                .and_then(|path| path.parent())
                .map_or_else(|| cwd.clone(), |parent| cwd.join(parent));
        }
        let folder_launch = app.files.visible;
        for path in paths.into_iter().filter(|_| !folder_launch) {
            if let Err(error) = app.open(&path) {
                if app.tabs.is_empty() {
                    return Err(format!("{path:?} · {error}").into());
                }
                app.status = Some(Status::warning(format!(
                    "{} · {}",
                    path.display(),
                    plain_error(&error)
                )));
            }
        }
        if app.tabs.is_empty() {
            app.add_tab(Tab::blank());
        }
        app.switch(app.workspace.groups[0].tabs[0]);
        if folder_launch {
            app.workspace.focus = Focus::Files;
        }
        if let Some((line, col)) = position {
            app.tab_mut().doc.goto(line, col);
        }
        Ok(app)
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[&self.active]
    }
    fn tab_mut(&mut self) -> &mut Tab {
        self.tabs.get_mut(&self.active).unwrap()
    }

    fn open(&mut self, path: &Path) -> io::Result<()> {
        let location = Location::resolve(path)?;
        if let Some((&id, _)) = self.tabs.iter().find(|(_, tab)| {
            tab.location
                .as_ref()
                .is_some_and(|open| open.same_target(&location))
        }) {
            self.switch(id);
            return Ok(());
        }
        let doc = disk::read(&location)?;
        if !location.read_only && !location.folder_writable {
            self.status = Some(Status::warning(format!(
                "{} · folder is not writable · use File → Save as to keep changes",
                location
                    .display
                    .file_name()
                    .map_or_else(|| "File".into(), |name| name.to_string_lossy())
            )));
        } else if !location.exists() {
            self.status = Some(Status::info(format!(
                "New file · Ctrl+S creates {}",
                location
                    .display
                    .file_name()
                    .map_or_else(|| "it".into(), |name| name.to_string_lossy())
            )));
        }
        let tab = Tab::new(doc, Some(location));
        if self.group().tabs.len() == 1
            && self.tab().location.is_none()
            && self.tab().doc.pristine()
        {
            self.tabs.insert(self.active, tab);
            self.switch(self.active);
        } else {
            let id = self.add_tab(tab);
            self.switch(id);
            if self.tabs.len() == 2 && self.status.is_none() {
                self.status = Some(Status::info("Drag a tab to an edge to split"));
            }
        }
        self.search = Search::default();
        self.reveal = true;
        Ok(())
    }

    pub fn prepare(&mut self, width: u16, height: u16) {
        let resized = self.workspace.layout.size != (width, height);
        if resized {
            self.tab_drag = None;
            self.shell_press = None;
            self.drag = None;
        }
        self.workspace
            .arrange(width, height, self.config.mascot, self.files.visible);
        if self.workspace_drag.is_some_and(|drag| {
            self.overlay.is_some()
                || !self.config.mouse
                || match drag {
                    WorkspaceDrag::Divider { divider, .. } => {
                        self.workspace.layout.divider(divider).is_empty()
                    }
                    WorkspaceDrag::Scrollbar { panel, .. } => self.panel_scrollbar(panel).is_none(),
                }
        }) {
            self.workspace_drag = None;
        }
        let terminal = self.workspace.layout.panel_content(Panel::Terminal);
        if !terminal.is_empty() {
            if let Some(shell) = self.shells.active_mut() {
                if let Err(error) = shell.resize(terminal.height, terminal.width) {
                    self.status = Some(Status::warning(format!("Terminal resize · {error}")));
                }
            }
        }
        let header = usize::from(self.workspace.layout.header);
        let strips = self.workspace.split() || self.tabs.len() > 1;
        self.geo = Geometry::new(
            width.into(),
            height.into(),
            self.tab().doc.text().len_lines(),
            self.config.line_numbers,
            strips,
            self.config.mascot,
        );
        let searching =
            matches!(&self.overlay, Some(Overlay::Prompt(prompt)) if prompt.kind.search());
        for (index, area) in self.workspace.layout.editors.into_iter().enumerate() {
            if area.is_empty() {
                continue;
            }
            let id = self.workspace.groups[index].selected;
            let tab = self.tabs.get_mut(&id).unwrap();
            let top = header + usize::from(strips && height >= 5 && area.height >= 2);
            let mut geo = Geometry::new(
                area.width.into(),
                height.into(),
                tab.doc.text().len_lines(),
                self.config.line_numbers,
                false,
                false,
            );
            geo.top = top;
            geo.rows = usize::from(area.bottom()).saturating_sub(top);
            let geo = tab.view.prepare(&tab.doc, geo, &self.config);
            let changed = tab.geo != geo;
            tab.geo = geo;
            if changed {
                tab.view.affinity = None;
                tab.view.preferred = None;
            }
            let active = id == self.active;
            if active && (self.reveal || changed) {
                let mut viewport = geo;
                if let Some(Overlay::Prompt(prompt)) = &self.overlay {
                    if searching {
                        let panel_height = (prompt.kind.fields().len() + 3)
                            .min(viewport.height.saturating_sub(2).max(1));
                        let panel_top = viewport.height.saturating_sub(panel_height + 2);
                        viewport.rows = viewport
                            .rows
                            .min(panel_top.saturating_sub(viewport.top).max(1));
                    }
                }
                tab.view.reveal(&tab.doc, viewport);
                self.reveal = false;
            }
            if !(active && searching) {
                tab.view.clamp_scroll(&tab.doc, geo);
            }
        }
    }

    fn group(&self) -> &Group {
        &self.workspace.groups[self.workspace.active_group]
    }

    fn add_tab(&mut self, tab: Tab) -> TabId {
        let id = self.next_tab;
        self.next_tab += 1;
        self.tabs.insert(id, tab);
        let group = &mut self.workspace.groups[self.workspace.active_group];
        group.tabs.push(id);
        group.selected = id;
        self.active = id;
        id
    }

    fn group_of(&self, id: TabId) -> usize {
        usize::from(self.workspace.groups[1].tabs.contains(&id))
    }

    fn collapse_empty_group(&mut self) {
        if self.workspace.groups[0].tabs.is_empty() {
            self.workspace.groups.swap(0, 1);
        }
    }

    fn move_tab(&mut self, id: TabId, group: usize, before: Option<TabId>) {
        if before == Some(id) {
            return;
        }
        let source = self.group_of(id);
        self.workspace.groups[source].remove(id);
        let target = &mut self.workspace.groups[group];
        let index = before
            .and_then(|id| target.tabs.iter().position(|&tab| tab == id))
            .unwrap_or(target.tabs.len());
        target.tabs.insert(index, id);
        self.collapse_empty_group();
        self.switch(id);
    }

    fn split_tab(&mut self, id: TabId, right: bool) {
        if self.workspace.split() {
            self.move_tab(id, 1 - self.group_of(id), None);
            return;
        }
        self.workspace.groups[0].remove(id);
        if self.workspace.groups[0].tabs.is_empty() {
            self.workspace.active_group = 0;
            self.add_tab(Tab::blank());
        }
        self.workspace.groups[1].tabs.push(id);
        if !right {
            self.workspace.groups.swap(0, 1);
        }
        self.switch(id);
    }

    fn cycle_tab(&mut self, group: usize, forward: bool) {
        let group = &self.workspace.groups[group];
        let index = group
            .tabs
            .iter()
            .position(|&id| id == group.selected)
            .unwrap();
        let delta = if forward { 1 } else { group.tabs.len() - 1 };
        self.switch(group.tabs[(index + delta) % group.tabs.len()]);
    }

    fn editable(&mut self) -> bool {
        if self.tab().read_only() {
            self.status = Some(Status::warning(
                "Read-only file · use File → Save as to edit a copy",
            ));
            false
        } else {
            true
        }
    }

    fn edited(&mut self) {
        let view = &mut self.tab_mut().view;
        view.affinity = None;
        view.preferred = None;
        self.reveal = true;
    }

    fn insert(&mut self, value: &str, edit: Edit) {
        if !self.editable() {
            return;
        }
        let doc = &mut self.tab_mut().doc;
        if !doc.fits(doc.selection().range(), value.len()) {
            self.status = Some(Status::warning(
                "Edit would exceed the 128 MiB document limit",
            ));
        } else if doc.insert(value, edit) {
            self.edited();
        }
    }

    fn paste_document(&mut self, value: &str) -> bool {
        if has_binary_control(value.as_bytes()) {
            self.status = Some(Status::warning("Paste contains unsupported control bytes"));
            return false;
        }
        if value.len() > MAX_TEXT_BYTES {
            self.status = Some(Status::warning("Paste exceeds the 128 MiB document limit"));
            return false;
        }
        if value.is_empty() {
            return false;
        }
        let value = self.tab().doc.paste_text(value);
        self.insert(&value, Edit::Atomic);
        self.status.is_none()
    }

    pub fn paste_event(&mut self, value: &str) {
        self.status = None;
        if self.overlay.is_none() && self.workspace.focus == Focus::Shell {
            self.paste_shell(value);
            return;
        }
        match self.overlay.take() {
            Some(Overlay::Prompt(mut prompt)) => {
                if prompt.focus < prompt.kind.fields().len() {
                    prompt.fields[prompt.focus].insert(value);
                    if prompt.focus == 0 {
                        self.update_search(&mut prompt);
                        prompt.refresh_paths();
                    }
                }
                self.overlay = Some(Overlay::Prompt(prompt));
            }
            Some(overlay) => self.overlay = Some(overlay),
            None => {
                self.paste_document(value);
            }
        }
    }

    fn copy(&mut self, cut: bool) {
        let tab = self.tab();
        let range = tab.doc.selection().range();
        if range.is_empty() || (cut && !self.editable()) {
            return;
        }
        let value = self.tab().doc.text().slice(range).to_string();
        let target = self.clipboard.copy(value, self.config.osc52);
        if cut {
            self.insert("", Edit::Atomic);
        }
        self.status = Some(Status::success(format!(
            "{} · {target}",
            if cut { "Cut" } else { "Copied" }
        )));
    }

    fn paste(&mut self) {
        if !self.editable() {
            return;
        }
        if let Some((value, source)) = self.clipboard.paste() {
            if self.paste_document(&value) {
                self.status = Some(Status::success(format!("Pasted · {source}")));
            }
        } else {
            self.status = Some(Status::warning(
                "Clipboard unavailable · use your terminal’s Paste command",
            ));
        }
    }

    fn indent(&mut self, enter: bool) {
        let doc = &self.tab().doc;
        if enter {
            let start = doc.selection().range().start;
            let range = doc.line_range(doc.line(start));
            let mut insertion = doc.newline().to_owned();
            if self.config.auto_indent {
                insertion.extend(
                    doc.text()
                        .slice(range.start..start.min(range.end))
                        .chars()
                        .take_while(|ch| matches!(ch, ' ' | '\t')),
                );
            }
            self.insert(&insertion, Edit::Atomic);
        } else if self.config.spaces {
            let tab = self.tab_mut();
            let x = tab.view.caret(&tab.doc).1;
            let spaces = self.config.tab_size - x % self.config.tab_size;
            self.insert(&" ".repeat(spaces), Edit::Atomic);
        } else {
            self.insert("\t", Edit::Atomic);
        }
    }

    fn select_all(&mut self) {
        let tab = self.tab_mut();
        tab.doc.select(Selection {
            anchor: Some(0),
            cursor: tab.doc.text().len_chars(),
        });
        self.edited();
    }

    fn navigate(&mut self, code: KeyCode, extend: bool, ctrl: bool) {
        let page = self.tab().geo.rows.saturating_sub(1).max(1) as isize;
        let tab = self.tab_mut();
        let pos = tab.doc.cursor();
        let selection = tab.doc.selection().range();
        let vertical = match code {
            KeyCode::Up => -1,
            KeyCode::Down => 1,
            KeyCode::PageUp => -page,
            KeyCode::PageDown => page,
            _ => 0,
        };
        let target = if vertical == 0 {
            tab.view.affinity = None;
            tab.view.preferred = None;
            match code {
                KeyCode::Left if !extend && !selection.is_empty() => selection.start,
                KeyCode::Right if !extend && !selection.is_empty() => selection.end,
                KeyCode::Left | KeyCode::Right if ctrl => {
                    tab.doc.word_step(pos, code == KeyCode::Right)
                }
                KeyCode::Left | KeyCode::Right => tab.doc.step(pos, code == KeyCode::Right),
                KeyCode::Home if ctrl => 0,
                KeyCode::End if ctrl => tab.doc.text().len_chars(),
                KeyCode::Home => tab.doc.line_range(tab.doc.line(pos)).start,
                KeyCode::End => tab.doc.line_range(tab.doc.line(pos)).end,
                _ => pos,
            }
        } else {
            tab.view.vertical(&tab.doc, vertical)
        };
        tab.doc.move_to(target, extend);
        self.reveal = true;
    }

    fn begin_prompt(&mut self, kind: PromptKind) {
        let mut prompt = Prompt {
            kind,
            fields: [Field::default(), Field::default()],
            focus: 0,
            origin: self.tab().doc.selection(),
            error: None,
            note: None,
            count: None,
            completion: kind.path().then(Completion::default),
        };
        if kind.search() {
            let tab = self.tab();
            let range = tab.doc.selection().range();
            if range.len() <= 256 {
                let selected = tab.doc.text().slice(range).to_string();
                if !selected.chars().any(char::is_control) {
                    prompt.fields[0].insert(&selected);
                }
            }
            prompt.fields[0].all = !prompt.fields[0].text.is_empty();
            self.search = Search::default();
            self.update_search(&mut prompt);
        }
        self.overlay = Some(Overlay::Prompt(prompt));
    }

    fn update_search(&mut self, prompt: &mut Prompt) {
        prompt.error = None;
        prompt.note = None;
        if !prompt.kind.search() {
            return;
        }
        if prompt.fields[0].text.is_empty() {
            prompt.count = None;
            self.tab_mut().doc.select(prompt.origin);
            self.edited();
        } else {
            self.find(prompt, false, Some(prompt.origin.cursor));
        }
    }

    fn find(&mut self, prompt: &mut Prompt, backward: bool, origin: Option<usize>) {
        let tab = self.tabs.get_mut(&self.active).unwrap();
        let query = &prompt.fields[0].text;
        prompt.note = None;
        prompt.count = None;
        if query.is_empty() {
            prompt.error = Some("Enter text to find".into());
            return;
        }
        self.search.prepare(&tab.doc);
        let range = tab.doc.selection().range();
        let from = origin.unwrap_or(if backward { range.start } else { range.end });
        let from = tab
            .doc
            .text()
            .char_to_byte(from.min(tab.doc.text().len_chars()));
        if let Some(range) = self.search.next(query, from, backward) {
            let to_char = |byte| tab.doc.text().byte_to_char(byte);
            tab.doc.select(Selection {
                anchor: Some(to_char(range.start)),
                cursor: to_char(range.end),
            });
            prompt.error = None;
            if origin.is_none() {
                if !backward && range.start < from {
                    prompt.note = Some("Wrapped to top".into());
                } else if backward && range.start >= from {
                    prompt.note = Some("Wrapped to bottom".into());
                }
            }
            prompt.count = self.search.position(query, range.start);
            self.edited();
        } else {
            let origin = prompt.origin;
            if origin.cursor <= tab.doc.text().len_chars()
                && origin
                    .anchor
                    .is_none_or(|a| a <= tab.doc.text().len_chars())
            {
                tab.doc.select(origin);
            }
            prompt.error = Some("No matches".into());
        }
    }

    fn replace(&mut self, prompt: &mut Prompt, all: bool) {
        if !self.editable() {
            prompt.error = self.status.take().map(|status| status.text);
            return;
        }
        let query = &prompt.fields[0].text;
        if query.is_empty() {
            prompt.error = Some("Enter text to find".into());
            return;
        }
        let replacement = &prompt.fields[1].text;
        let tab = self.tabs.get_mut(&self.active).unwrap();
        if all {
            self.search.prepare(&tab.doc);
            let count = self.search.text.matches(query).count();
            if count > 0 && query != replacement {
                let remaining = self.search.text.len() - query.len() * count;
                if replacement.len()
                    > (MAX_TEXT_BYTES - if tab.doc.bom { 3 } else { 0 } - remaining) / count
                {
                    prompt.error =
                        Some("Replacement would exceed the 128 MiB document limit".into());
                    return;
                }
                let caret = tab.doc.text().char_to_byte(tab.doc.cursor());
                let caret = replaced_offset(&self.search.text, query, replacement, caret);
                let text = self.search.text.replace(query, replacement);
                tab.doc
                    .replace(0..tab.doc.text().len_chars(), &text, Edit::Atomic);
                let caret = tab.doc.text().byte_to_char(caret);
                tab.doc.move_to(caret, false);
                self.edited();
            }
            prompt.origin = self.tab().doc.selection();
            prompt.count = None;
            if count == 0 {
                prompt.error = Some("No matches".into());
            } else {
                prompt.note = Some(format!(
                    "Replaced {count} match{}",
                    if count == 1 { "" } else { "es" }
                ));
            }
        } else {
            let range = tab.doc.selection().range();
            if tab.doc.text().slice(range.clone()) == query.as_str() {
                if query != replacement {
                    if !tab.doc.fits(range.clone(), replacement.len()) {
                        prompt.error =
                            Some("Replacement would exceed the 128 MiB document limit".into());
                        return;
                    }
                    tab.doc.replace(range, replacement, Edit::Atomic);
                }
                prompt.origin = tab.doc.selection();
            }
            self.find(prompt, false, None);
        }
        self.search.prepare(&self.tabs[&self.active].doc);
    }

    fn submit(&mut self, mut prompt: Prompt, button: usize) {
        let text = &prompt.fields[0].text;
        let result = match prompt.kind {
            PromptKind::Open => self
                .open(&path_completion::expand(text))
                .map_err(|error| plain_error(&error)),
            PromptKind::Folder => {
                let path = path_completion::expand(text);
                std::fs::canonicalize(path)
                    .and_then(|path| {
                        std::fs::read_dir(&path)?;
                        Ok(path)
                    })
                    .map(|path| {
                        self.files.open_root(path);
                        self.files.visible = true;
                        self.workspace.focus = Focus::Files;
                    })
                    .map_err(|error| plain_error(&error))
            }
            PromptKind::SaveAs(pending) => {
                let path = path_completion::expand(text);
                let index = match pending {
                    Pending::Close(index) => index,
                    _ => self.active,
                };
                match disk::new_location(&path).and_then(|mut location| {
                    let tab = self.tabs.get_mut(&index).unwrap();
                    let result = disk::save(&mut tab.doc, &mut location)?;
                    tab.location = Some(location);
                    tab.syntax = Syntax::default();
                    Ok(result)
                }) {
                    Ok(result) => {
                        if let Ok(path) = std::fs::canonicalize(path) {
                            self.files.refresh_parent(&path);
                        }
                        self.report_save(result, index);
                        self.finish(pending, true);
                        return;
                    }
                    Err(error) => Err(plain_error(&error)),
                }
            }
            PromptKind::Goto => {
                let (line, col) = text.trim().split_once(':').unwrap_or((text.trim(), "1"));
                match line.parse::<usize>().ok().zip(col.parse::<usize>().ok()) {
                    Some((line, col)) if line > 0 && col > 0 => {
                        self.tab_mut().doc.goto(line, col);
                        self.edited();
                        Ok(())
                    }
                    _ => Err("Not a line number · try 42 or 42:7".into()),
                }
            }
            PromptKind::Find => {
                self.find(&mut prompt, button == 1, None);
                self.overlay = Some(Overlay::Prompt(prompt));
                return;
            }
            PromptKind::Replace => {
                if button == 0 {
                    self.find(&mut prompt, false, None);
                } else {
                    self.replace(&mut prompt, button == 2);
                }
                self.overlay = Some(Overlay::Prompt(prompt));
                return;
            }
        };
        if let Err(error) = result {
            prompt.error = Some(error);
            self.overlay = Some(Overlay::Prompt(prompt));
        }
    }

    fn report_save(&mut self, result: disk::Save, index: usize) {
        self.status = Some(match result {
            disk::Save::Unchanged => Status::info("No changes to save"),
            disk::Save::Written {
                warning: Some(warning),
            } => Status::warning(warning),
            disk::Save::Written { warning: None } => {
                Status::success(format!("Saved {}", self.tabs[&index].name()))
            }
        });
    }

    fn save(&mut self, index: usize, pending: Pending) -> bool {
        let tab = self.tabs.get_mut(&index).unwrap();
        let Some(location) = tab.location.as_mut() else {
            self.begin_prompt(PromptKind::SaveAs(pending));
            return false;
        };
        let created = !location.exists();
        match disk::save(&mut tab.doc, location) {
            Ok(result) => {
                if created {
                    self.files.refresh_parent(&location.display);
                }
                self.report_save(result, index);
                true
            }
            Err(error) => {
                self.status = Some(Status::warning(format!(
                    "Save failed · {}",
                    plain_error(&error)
                )));
                false
            }
        }
    }

    fn finish(&mut self, pending: Pending, save: bool) {
        match pending {
            Pending::Stay => {}
            Pending::Close(index) => {
                if save && self.tabs[&index].doc.dirty() && !self.save(index, pending) {
                    return;
                }
                let group = self.group_of(index);
                self.workspace.groups[group].remove(index);
                self.tabs.remove(&index);
                if self.tabs.is_empty() {
                    self.workspace.active_group = 0;
                    self.add_tab(Tab::blank());
                } else {
                    self.collapse_empty_group();
                    let next = if self.active == index {
                        let group = if self.workspace.groups[group].tabs.is_empty() {
                            0
                        } else {
                            group
                        };
                        self.workspace.groups[group].selected
                    } else {
                        self.active
                    };
                    if next == self.active {
                        self.workspace.active_group = self.group_of(next);
                    } else {
                        self.switch(next);
                    }
                }
            }
            Pending::Quit => {
                if save {
                    while let Some(index) = self
                        .tabs
                        .iter()
                        .find_map(|(&id, tab)| tab.doc.dirty().then_some(id))
                    {
                        self.switch(index);
                        if !self.save(index, pending) {
                            self.reveal = true;
                            return;
                        }
                    }
                }
                if self.shells.live() {
                    self.overlay = Some(Overlay::Confirm {
                        pending: Pending::QuitShells,
                        index: 1,
                    });
                } else {
                    self.exiting = true;
                }
            }
            Pending::QuitShells => self.exiting = true,
            Pending::EndShell(index) => self.shells.remove(index),
        }
    }

    fn confirm(&mut self, pending: Pending) {
        let dirty = match pending {
            Pending::Quit => self.tabs.values().any(|tab| tab.doc.dirty()),
            Pending::Close(index) => self.tabs[&index].doc.dirty(),
            Pending::Stay => false,
            Pending::QuitShells => true,
            Pending::EndShell(index) => self.shells.sessions[index].running(),
        };
        if dirty {
            self.overlay = Some(Overlay::Confirm { pending, index: 0 });
        } else {
            self.finish(pending, false);
        }
    }

    fn switch(&mut self, index: usize) {
        let group = self.group_of(index);
        self.workspace.active_group = group;
        self.workspace.groups[group].selected = index;
        self.workspace.focus = Focus::Editor;
        self.active = index;
        self.search = Search::default();
        self.click = None;
        self.drag = None;
    }

    fn finish_appearance(&mut self, mut editor: appearance::Editor, button: usize) {
        let status = match button {
            0 => "Appearance applied for this session".into(),
            1 => match editor.draft.save_appearance() {
                Ok(warning) => warning.unwrap_or_else(|| "Appearance saved as default".into()),
                Err(error) => {
                    editor.focus = Setting::ALL.len() + button;
                    let error = format!("Could not save appearance · {error}");
                    self.status = Some(Status::warning(error.clone()));
                    editor.error = Some(error);
                    self.overlay = Some(Overlay::Appearance(editor));
                    return;
                }
            },
            _ => return,
        };
        let wrap_changed = self.config.word_wrap != editor.draft.word_wrap;
        let layout_changed = wrap_changed
            || self.config.line_numbers != editor.draft.line_numbers
            || self.config.mascot != editor.draft.mascot;
        self.config.apply_appearance(&editor.draft);
        if wrap_changed {
            for tab in self.tabs.values_mut() {
                tab.view.top.part = 0;
                tab.view.left = 0;
            }
        }
        if layout_changed {
            self.edited();
        }
        self.status = Some(Status::success(status));
    }

    pub fn act(&mut self, action: Action) {
        self.status = None;
        let old = self.overlay.take();
        // View toggles keep their menu open so the check mark visibly changes.
        let menu = match (&old, action) {
            (
                Some(Overlay::Menu {
                    kind,
                    index,
                    offset,
                }),
                Action::Numbers | Action::Wrap | Action::Mouse | Action::Syntax | Action::Minimap,
            ) => Some(Overlay::Menu {
                kind: *kind,
                index: *index,
                offset: *offset,
            }),
            _ => None,
        };
        if matches!(&old, Some(Overlay::Prompt(prompt)) if prompt.kind.search())
            && !matches!(action, Action::Field(..) | Action::Submit(_))
        {
            self.search = Search::default();
        }
        match action {
            Action::FileMenu
            | Action::EditMenu
            | Action::ViewMenu
            | Action::FilesMenu
            | Action::ShellMenu => {
                let kind = match action {
                    Action::FileMenu => Menu::File,
                    Action::EditMenu => Menu::Edit,
                    Action::FilesMenu => Menu::Files,
                    Action::ShellMenu => Menu::Shells,
                    _ => Menu::View,
                };
                self.overlay = Some(Overlay::Menu {
                    kind,
                    index: 0,
                    offset: 0,
                });
            }
            Action::Help => self.overlay = Some(Overlay::Help { offset: 0 }),
            Action::HelpUp | Action::HelpDown => {
                if let Some(Overlay::Help { offset }) = old {
                    let offset = if action == Action::HelpUp {
                        offset.saturating_sub(3)
                    } else {
                        offset + 3
                    };
                    self.overlay = Some(Overlay::Help { offset });
                }
            }
            Action::CloseDialog => {}
            Action::New => {
                let id = self.add_tab(Tab::blank());
                self.switch(id);
            }
            Action::Open => self.begin_prompt(PromptKind::Open),
            Action::Save => {
                self.save(self.active, Pending::Stay);
            }
            Action::SaveAs => self.begin_prompt(PromptKind::SaveAs(Pending::Stay)),
            Action::CloseTab => self.confirm(Pending::Close(self.active)),
            Action::CloseTabAt(index) => self.confirm(Pending::Close(index)),
            Action::Quit => self.confirm(Pending::Quit),
            Action::Undo | Action::Redo => {
                if self.editable() {
                    let changed = if action == Action::Undo {
                        self.tab_mut().doc.undo()
                    } else {
                        self.tab_mut().doc.redo()
                    };
                    if changed {
                        self.edited();
                    } else {
                        self.status = Some(Status::info(if action == Action::Undo {
                            "Nothing to undo"
                        } else {
                            "Nothing to redo"
                        }));
                    }
                }
            }
            Action::Copy => self.copy(false),
            Action::Cut => self.copy(true),
            Action::Paste => self.paste(),
            Action::SelectAll => self.select_all(),
            Action::Find => self.begin_prompt(PromptKind::Find),
            Action::Replace => self.begin_prompt(PromptKind::Replace),
            Action::Goto => self.begin_prompt(PromptKind::Goto),
            Action::Numbers => {
                self.config.line_numbers = !self.config.line_numbers;
                self.edited();
            }
            Action::Wrap => {
                self.config.word_wrap = !self.config.word_wrap;
                let tab = self.tab_mut();
                tab.view.top.part = 0;
                tab.view.left = 0;
                self.edited();
            }
            Action::Mouse => {
                self.config.mouse = !self.config.mouse;
                self.status = Some(Status::info(if self.config.mouse {
                    "Mouse capture on"
                } else {
                    "Mouse capture off · F2 brings it back"
                }));
            }
            Action::Syntax => self.config.syntax = !self.config.syntax,
            Action::Minimap => {
                self.config.minimap = !self.config.minimap;
                self.status = Some(Status::info(if !self.config.minimap {
                    "Minimap off"
                } else if self.tab().geo.can_show_minimap() {
                    "Minimap on"
                } else {
                    "Minimap on · enlarge the terminal to show it"
                }));
            }
            Action::Appearance => {
                self.drag = None;
                self.overlay = Some(Overlay::Appearance(appearance::Editor::new(&self.config)));
            }
            Action::AppearanceFocus(index) => {
                if let Some(Overlay::Appearance(mut editor)) = old {
                    editor.focus = index;
                    self.overlay = Some(Overlay::Appearance(editor));
                }
            }
            Action::AppearanceChange(index, forward) => {
                if let Some(Overlay::Appearance(mut editor)) = old {
                    editor.change(index, forward);
                    self.overlay = Some(Overlay::Appearance(editor));
                }
            }
            Action::AppearanceFinish(button) => {
                if let Some(Overlay::Appearance(editor)) = old {
                    self.finish_appearance(editor, button);
                }
            }
            Action::Tab(index) => self.switch(index),
            Action::PrevTab => self.cycle_tab(self.workspace.active_group, false),
            Action::NextTab => self.cycle_tab(self.workspace.active_group, true),
            Action::GroupTab(group, forward) => self.cycle_tab(group, forward),
            Action::Split(right) => self.split_tab(self.active, right),
            Action::MoveOtherGroup if self.workspace.split() => {
                self.move_tab(self.active, 1 - self.workspace.active_group, None);
            }
            Action::OtherGroup if self.workspace.split() => {
                self.switch(self.workspace.groups[1 - self.workspace.active_group].selected);
            }
            Action::JoinGroups if self.workspace.split() => {
                let right = std::mem::take(&mut self.workspace.groups[1]);
                self.workspace.groups[0].tabs.extend(right.tabs);
                self.switch(self.active);
            }
            Action::Reorder(right) => {
                let group = &mut self.workspace.groups[self.workspace.active_group];
                let index = group.tabs.iter().position(|&id| id == self.active).unwrap();
                let next = if right {
                    (index + 1).min(group.tabs.len() - 1)
                } else {
                    index.saturating_sub(1)
                };
                group.tabs.swap(index, next);
            }
            Action::Files => {
                self.files.visible = !self.files.visible;
                self.workspace.focus = if self.files.visible {
                    self.files.ensure_root();
                    Focus::Files
                } else {
                    Focus::Editor
                };
            }
            Action::FileRow(index) => self.file_row(index),
            Action::Folder => self.begin_prompt(PromptKind::Folder),
            Action::RefreshFiles => self.files.refresh(),
            Action::HideDotfiles => {
                self.files.hide_dotfiles = !self.files.hide_dotfiles;
                self.files.rebuild();
            }
            Action::Terminal => {
                if self.workspace.terminal_visible {
                    self.workspace.terminal_visible = false;
                    self.workspace.focus = Focus::Editor;
                } else if self.shells.sessions.is_empty() {
                    self.new_shell();
                } else {
                    self.workspace.terminal_visible = true;
                    self.workspace.focus = Focus::Shell;
                }
            }
            Action::ShellNew => self.new_shell(),
            Action::SelectShell(index) => {
                if index < self.shells.sessions.len() {
                    self.shells.selected = index;
                    self.workspace.terminal_visible = true;
                    self.workspace.focus = Focus::Shell;
                }
            }
            Action::ShellEnd => {
                if !self.shells.sessions.is_empty() {
                    self.confirm(Pending::EndShell(self.shells.selected));
                }
            }
            Action::ShellCopy => {
                let text = self
                    .shells
                    .active_mut()
                    .and_then(|shell| shell.selected_text());
                if let Some(text) = text {
                    let source = self.clipboard.copy(text, self.config.osc52);
                    self.status = Some(Status::success(format!("Copied · {source}")));
                } else {
                    self.status = Some(Status::info("Drag across terminal text to select it"));
                }
            }
            Action::ShellPaste => {
                if let Some((value, _)) = self.clipboard.paste() {
                    self.paste_shell(&value);
                }
            }
            Action::FocusEditor => self.workspace.focus = Focus::Editor,
            Action::JoinGroups | Action::OtherGroup | Action::MoveOtherGroup => {}
            Action::Field(index, position) => {
                if let Some(Overlay::Prompt(mut prompt)) = old {
                    prompt.focus = index;
                    prompt.fields[index].all = false;
                    prompt.fields[index].cursor = position;
                    prompt.refresh_paths();
                    self.overlay = Some(Overlay::Prompt(prompt));
                }
            }
            Action::CompletePath(index) => {
                if let Some(Overlay::Prompt(mut prompt)) = old {
                    prompt.complete_path(index);
                    self.overlay = Some(Overlay::Prompt(prompt));
                }
            }
            Action::Submit(button) => {
                if let Some(Overlay::Prompt(prompt)) = old {
                    self.submit(prompt, button);
                }
            }
            Action::Confirm(index) => {
                if let Some(Overlay::Confirm { pending, .. }) = old {
                    if index < Self::confirmation_buttons(pending) - 1 {
                        self.finish(pending, index == 0);
                    }
                }
            }
        }
        if menu.is_some() {
            self.overlay = menu;
        }
    }

    fn dialog_key(&mut self, overlay: Overlay, key: KeyEvent) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code == KeyCode::Esc {
            if matches!(overlay, Overlay::Prompt(prompt) if prompt.kind.search()) {
                self.search = Search::default();
            }
            return;
        }
        match overlay {
            Overlay::Prompt(mut prompt) => {
                if prompt.completion_key(key) {
                    self.overlay = Some(Overlay::Prompt(prompt));
                    return;
                }
                let fields = prompt.kind.fields().len();
                let count = fields + prompt.kind.buttons().len();
                match key.code {
                    KeyCode::Tab | KeyCode::BackTab => {
                        prompt.focus = (prompt.focus
                            + if shift || key.code == KeyCode::BackTab {
                                count - 1
                            } else {
                                1
                            })
                            % count;
                    }
                    KeyCode::Enter => {
                        let button = if prompt.focus >= fields {
                            prompt.focus - fields
                        } else if prompt.kind == PromptKind::Find {
                            usize::from(shift)
                        } else if prompt.kind == PromptKind::Replace {
                            1
                        } else {
                            0
                        };
                        self.submit(prompt, button);
                        return;
                    }
                    KeyCode::F(3) if prompt.kind.search() => {
                        self.find(&mut prompt, shift, None);
                    }
                    KeyCode::Char('g') if ctrl && prompt.kind.search() => {
                        self.find(&mut prompt, shift, None);
                    }
                    _ if prompt.focus < fields => {
                        let field = &mut prompt.fields[prompt.focus];
                        let previous = (field.cursor, field.all);
                        let edited = field.edit(key, &mut self.clipboard);
                        let cursor_moved = previous != (field.cursor, field.all);
                        if edited {
                            prompt.error = None;
                            prompt.note = None;
                            if prompt.focus == 0 {
                                self.update_search(&mut prompt);
                            }
                        }
                        if prompt.focus == 0 && (edited || cursor_moved) {
                            prompt.refresh_paths();
                        }
                    }
                    _ => {}
                }
                self.overlay = Some(Overlay::Prompt(prompt));
            }
            Overlay::Confirm { pending, mut index } => {
                let count = Self::confirmation_buttons(pending);
                match key.code {
                    KeyCode::Left | KeyCode::BackTab => index = (index + count - 1) % count,
                    KeyCode::Right | KeyCode::Tab => index = (index + 1) % count,
                    KeyCode::Enter => {
                        if index < count - 1 {
                            self.finish(pending, index == 0);
                        }
                        return;
                    }
                    _ => {}
                }
                self.overlay = Some(Overlay::Confirm { pending, index });
            }
            Overlay::Menu {
                mut kind,
                mut index,
                mut offset,
            } => {
                let entries = kind.entries(self.workspace.split(), &self.shells);
                match key.code {
                    KeyCode::Left | KeyCode::Right => {
                        kind = match (kind, key.code == KeyCode::Right) {
                            (Menu::File, true) | (Menu::View, false) => Menu::Edit,
                            (Menu::Edit, true) | (Menu::File, false) => Menu::View,
                            (Menu::Files | Menu::Shells, _) => Menu::View,
                            _ => Menu::File,
                        };
                        index = 0;
                        offset = 0;
                    }
                    KeyCode::Up => index = (index + entries.len() - 1) % entries.len(),
                    KeyCode::Down | KeyCode::Tab => index = (index + 1) % entries.len(),
                    KeyCode::Enter => {
                        self.overlay = Some(Overlay::Menu {
                            kind,
                            index,
                            offset,
                        });
                        self.act(entries[index].2);
                        return;
                    }
                    _ => {}
                }
                self.overlay = Some(Overlay::Menu {
                    kind,
                    index,
                    offset,
                });
            }
            Overlay::Help { offset } => {
                let page = self.geo.height.saturating_sub(4).max(1);
                self.overlay = Some(Overlay::Help {
                    offset: match key.code {
                        KeyCode::Down => offset + 1,
                        KeyCode::Up => offset.saturating_sub(1),
                        KeyCode::PageDown => offset + page,
                        KeyCode::PageUp => offset.saturating_sub(page),
                        KeyCode::Home => 0,
                        _ => offset,
                    },
                });
            }
            Overlay::Appearance(mut editor) => {
                match key.code {
                    KeyCode::Up | KeyCode::BackTab => editor.move_focus(false),
                    KeyCode::Down => editor.move_focus(true),
                    KeyCode::Tab => editor.move_focus(!shift),
                    KeyCode::Left | KeyCode::Right => {
                        editor.move_horizontal(key.code == KeyCode::Right)
                    }
                    KeyCode::Home => editor.focus = 0,
                    KeyCode::End => editor.focus = appearance::FOCUS_COUNT - 1,
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        if let Some(button) = editor.focus.checked_sub(Setting::ALL.len()) {
                            self.finish_appearance(editor, button);
                            return;
                        }
                        editor.change(editor.focus, true);
                    }
                    _ => {}
                }
                self.overlay = Some(Overlay::Appearance(editor));
            }
        }
    }

    fn confirmation_buttons(pending: Pending) -> usize {
        if matches!(pending, Pending::QuitShells | Pending::EndShell(_)) {
            2
        } else {
            3
        }
    }

    pub fn background(&mut self) -> bool {
        let mut redraw = self.files.poll() && self.files.visible;
        let mut failed = Vec::new();
        for (index, shell) in self.shells.sessions.iter_mut().enumerate() {
            match shell.pump() {
                Ok(changed) => {
                    redraw |=
                        changed && self.workspace.terminal_visible && index == self.shells.selected
                }
                Err(error) => {
                    self.status = Some(Status::warning(format!("Terminal · {error}")));
                    failed.push(index);
                    redraw = true;
                }
            }
        }
        for index in failed.into_iter().rev() {
            self.shells.remove(index);
            if matches!(
                self.overlay,
                Some(Overlay::Confirm {
                    pending: Pending::EndShell(_),
                    ..
                })
            ) {
                self.overlay = None;
            }
        }
        redraw
    }

    pub fn background_busy(&self) -> bool {
        self.files.busy() || self.shells.busy()
    }

    fn new_shell(&mut self) {
        let was_visible = self.workspace.terminal_visible;
        let previous = self.workspace.focus;
        self.workspace.terminal_visible = true;
        self.workspace.focus = Focus::Shell;
        let (width, height) = self.workspace.layout.size;
        self.workspace
            .arrange(width, height, self.config.mascot, self.files.visible);
        let area = self.workspace.layout.panel_content(Panel::Terminal);
        if let Err(error) =
            self.shells
                .start(&self.files.root, area.height.max(1), area.width.max(1))
        {
            self.workspace.terminal_visible = was_visible;
            self.workspace.focus = previous;
            self.status = Some(Status::warning(format!("Could not start shell · {error}")));
        }
    }

    fn paste_shell(&mut self, value: &str) {
        if let Some(shell) = self.shells.active_mut() {
            if let Err(error) = shell.paste(value) {
                self.status = Some(Status::warning(error.to_string()));
            }
        }
    }

    pub fn shell_mouse_motion(&self) -> bool {
        self.overlay.is_none()
            && !self.workspace.layout.terminal.is_empty()
            && self
                .shells
                .sessions
                .get(self.shells.selected)
                .is_some_and(|shell| {
                    shell.screen().mouse_protocol_mode() == vt100::MouseProtocolMode::AnyMotion
                })
    }

    fn shell_mouse(&mut self, event: MouseEvent) -> bool {
        let area = self.workspace.layout.panel_content(Panel::Terminal);
        let captured = matches!(event.kind, MouseEventKind::Drag(button) | MouseEventKind::Up(button)
            if self.shell_press == Some(button));
        if area.is_empty() || !captured && !area.contains((event.column, event.row).into()) {
            return false;
        }
        match event.kind {
            MouseEventKind::Down(button) => {
                self.workspace.focus = Focus::Shell;
                self.shell_press = Some(button);
            }
            MouseEventKind::Up(_) => self.shell_press = None,
            _ => {}
        }
        if let Some(shell) = self.shells.active_mut() {
            let x = event.column.clamp(area.left(), area.right() - 1) - area.x;
            let y = event.row.clamp(area.top(), area.bottom() - 1) - area.y;
            if let Err(error) = shell.mouse(event, x, y) {
                self.status = Some(Status::warning(error.to_string()));
            }
        }
        true
    }

    fn file_row(&mut self, index: usize) {
        let Some(row) = self.files.rows.get(index) else {
            return;
        };
        self.workspace.focus = Focus::Files;
        self.files.selected = index;
        match row.kind {
            RowKind::Folder(_) => self.files.toggle(row.path.clone()),
            RowKind::File | RowKind::Link => {
                if let Err(error) = self.open(&row.path.clone()) {
                    self.status = Some(Status::warning(plain_error(&error)));
                }
            }
            RowKind::Message if row.retry => self.files.load(row.path.clone()),
            RowKind::Message => {}
        }
    }

    fn files_key(&mut self, key: KeyEvent) -> bool {
        let index = self.files.selected;
        let row = self.files.rows.get(index);
        match key.code {
            KeyCode::Up => self.files.selected = index.saturating_sub(1),
            KeyCode::Down => {
                self.files.selected = (index + 1).min(self.files.rows.len().saturating_sub(1))
            }
            KeyCode::Right if row.is_some_and(|row| matches!(row.kind, RowKind::Folder(true))) => {
                if self
                    .files
                    .rows
                    .get(index + 1)
                    .is_some_and(|next| next.depth > row.unwrap().depth)
                {
                    self.files.selected += 1;
                }
            }
            KeyCode::Left if row.is_some_and(|row| matches!(row.kind, RowKind::Folder(true))) => {
                self.file_row(index)
            }
            KeyCode::Left => self.files.selected = self.files.parent_row().unwrap_or(index),
            KeyCode::Right | KeyCode::Enter => self.file_row(index),
            KeyCode::Esc => self.workspace.focus = Focus::Editor,
            _ => return false,
        }
        self.files.reveal(usize::from(
            self.workspace.layout.files.height.saturating_sub(1),
        ));
        true
    }

    pub fn key(&mut self, key: KeyEvent) {
        self.status = None;
        self.click = None;
        self.drag = None;
        let tab_dragged = self.tab_drag.take().is_some();
        if key.code == KeyCode::Esc && (tab_dragged || self.workspace_drag.take().is_some()) {
            return;
        }
        if self.overlay.is_none() && key.modifiers == KeyModifiers::CONTROL {
            let toggle = match key.code {
                KeyCode::Char('b') => Some(Action::Files),
                KeyCode::Char('j') => Some(Action::Terminal),
                _ => None,
            };
            if let Some(action) = toggle {
                self.act(action);
                return;
            }
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if self.overlay.is_none() && self.workspace.focus == Focus::Shell {
            if key.code == KeyCode::F(10) {
                let entries = Menu::View.entries(self.workspace.split(), &self.shells);
                let index = entries
                    .iter()
                    .position(|entry| entry.2 == Action::FocusEditor)
                    .unwrap();
                self.overlay = Some(Overlay::Menu {
                    kind: Menu::View,
                    index,
                    offset: 0,
                });
            } else if let Some(shell) = self.shells.active_mut() {
                if let Err(error) = shell.key(key) {
                    self.status = Some(Status::warning(error.to_string()));
                }
            }
            return;
        }
        if key.code == KeyCode::F(2) {
            let overlay = self.overlay.take();
            self.act(Action::Mouse);
            self.overlay = overlay;
            return;
        }
        if key.code == KeyCode::F(1) {
            if matches!(self.overlay, Some(Overlay::Help { .. })) {
                self.overlay = None;
            } else if self.overlay.is_none() {
                self.act(Action::Help);
            }
            return;
        }
        if let Some(overlay) = self.overlay.take() {
            self.dialog_key(overlay, key);
            return;
        }
        if self.workspace.focus == Focus::Files
            && (self.files_key(key) || !ctrl && !matches!(key.code, KeyCode::F(_)))
        {
            return;
        }
        if let Some(index) = numbered_tab(key) {
            if let Some(&id) = self.group().tabs.get(index) {
                self.act(Action::Tab(id));
            }
            return;
        }
        if ctrl && !alt {
            let action = match key.code {
                KeyCode::Char('q') => Some(Action::Quit),
                KeyCode::Char('s') if shift => Some(Action::SaveAs),
                KeyCode::Char('s') => Some(Action::Save),
                KeyCode::Char('o') => Some(Action::Open),
                KeyCode::Char('a') => Some(Action::SelectAll),
                KeyCode::Char('c') => Some(Action::Copy),
                KeyCode::Char('x') => Some(Action::Cut),
                KeyCode::Char('v') => Some(Action::Paste),
                KeyCode::Char('z') if shift => Some(Action::Redo),
                KeyCode::Char('z') => Some(Action::Undo),
                KeyCode::Char('y') => Some(Action::Redo),
                KeyCode::Char('f') => Some(Action::Find),
                KeyCode::Char('h') => Some(Action::Replace),
                KeyCode::Char('g') => Some(Action::Goto),
                KeyCode::PageUp => Some(Action::PrevTab),
                KeyCode::PageDown => Some(Action::NextTab),
                _ => None,
            };
            if let Some(action) = action {
                self.act(action);
                return;
            }
        }
        match key.code {
            KeyCode::F(10) => self.act(Action::FileMenu),
            KeyCode::F(4) => self.act(Action::Replace),
            KeyCode::F(6) => self.act(Action::Appearance),
            KeyCode::Left
            | KeyCode::Right
            | KeyCode::Up
            | KeyCode::Down
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::PageUp
            | KeyCode::PageDown => self.navigate(key.code, shift, ctrl || alt),
            KeyCode::Backspace | KeyCode::Delete if !ctrl && !alt => {
                if self.editable() && self.tab_mut().doc.delete(key.code == KeyCode::Delete) {
                    self.edited();
                }
            }
            KeyCode::Enter if !ctrl && !alt => self.indent(true),
            KeyCode::Tab if !ctrl && !alt => self.indent(false),
            KeyCode::Esc => {
                let cursor = self.tab().doc.cursor();
                self.tab_mut().doc.move_to(cursor, false);
            }
            KeyCode::Char(ch) if !ctrl && !alt && !ch.is_control() => {
                self.insert(ch.encode_utf8(&mut [0; 4]), Edit::Typing)
            }
            _ => {}
        }
    }

    fn line_selection(doc: &Document, row: Row) -> Range<usize> {
        doc.text().line_to_char(row.line)..doc.text().line_to_char(row.line + 1)
    }

    fn scroll(&mut self, amount: isize) {
        let geo = self.tab().geo;
        let tab = self.tab_mut();
        tab.view.top = tab.view.shift(&tab.doc, tab.view.top, amount);
        tab.view.clamp_scroll(&tab.doc, geo);
        self.reveal = false;
    }

    fn scroll_to_offset(&mut self, offset: usize) {
        let geo = self.tab().geo;
        let tab = self.tab_mut();
        tab.view.scroll_to_offset(&tab.doc, geo, offset);
        self.reveal = false;
    }

    fn drop_target(&self, x: u16, y: u16, id: TabId) -> Option<DropTarget> {
        let position = (x, y).into();
        let group = self
            .workspace
            .layout
            .editors
            .iter()
            .position(|area| area.contains(position))?;
        let area = self.workspace.layout.editors[group];
        let tabs = &self.workspace.groups[group].tabs;
        if y == area.y && self.tabs[&self.workspace.groups[group].selected].geo.top > usize::from(y)
        {
            let closest = self.hits.iter().find(|hit| {
                hit.area.y == y
                    && hit.area.right() > x
                    && matches!(hit.action, Action::Tab(tab) if tabs.contains(&tab))
            });
            let (before, marker) = closest.map_or((None, x), |hit| {
                let Action::Tab(tab) = hit.action else {
                    unreachable!()
                };
                if x < hit.area.x + hit.area.width.div_ceil(2) {
                    (Some(tab), hit.area.x)
                } else {
                    let index = tabs.iter().position(|&id| id == tab).unwrap();
                    (tabs.get(index + 1).copied(), hit.area.right())
                }
            });
            return Some(DropTarget {
                action: Drop::Move(group, before),
                marker: Rect::new(marker.min(area.right() - 1), y, 1, 1),
            });
        }
        if self.workspace.split() {
            return (group != self.group_of(id)).then_some(DropTarget {
                action: Drop::Move(group, None),
                marker: Rect::new(area.x, area.y, 1, area.height),
            });
        }
        if area.width < 49 || area.height < 3 {
            return None;
        }
        let local = x - area.x;
        let quarter = area.width / 4;
        let right = local >= area.width - quarter;
        (right || local < quarter).then_some(DropTarget {
            action: Drop::Split(right),
            marker: Rect::new(area.x + area.width / 2, area.y, 1, area.height),
        })
    }

    pub fn panel_scrollbar(&self, panel: Panel) -> Option<(Rect, Scrollbar)> {
        let area = self.workspace.layout.scrollbar(panel);
        if area.is_empty() {
            return None;
        }
        let height = usize::from(area.height);
        let bar = match panel {
            Panel::Files => {
                let total = self.files.rows.len();
                Scrollbar::new(
                    height,
                    total,
                    total.saturating_sub(height),
                    self.files.offset,
                )?
            }
            Panel::Terminal => {
                let screen = self.shells.sessions.get(self.shells.selected)?.screen();
                let history = screen.scrollback_len();
                Scrollbar::new(
                    height,
                    height + history,
                    history,
                    history.saturating_sub(screen.scrollback()),
                )?
            }
        };
        Some((area, bar))
    }

    pub fn dragging_panel_scrollbar(&self, panel: Panel) -> bool {
        matches!(self.workspace_drag, Some(WorkspaceDrag::Scrollbar { panel: active, .. }) if panel == active)
    }

    pub fn resizing_divider(&self, divider: Divider) -> bool {
        matches!(self.workspace_drag, Some(WorkspaceDrag::Divider { divider: active, .. }) if divider == active)
    }

    fn set_panel_scroll(&mut self, panel: Panel, offset: usize) {
        match panel {
            Panel::Files => self.files.offset = offset,
            Panel::Terminal => {
                if let Some(shell) = self.shells.active_mut() {
                    let offset = shell.screen().scrollback_len().saturating_sub(offset);
                    shell.scroll_history(offset);
                }
            }
        }
    }

    fn workspace_mouse(&mut self, kind: MouseEventKind, position: Position) -> bool {
        if kind == MouseEventKind::Down(MouseButton::Left) {
            if let Some(divider) = self.workspace.layout.divider_at(position) {
                let line = self.workspace.layout.divider(divider);
                let axis = divider.axis(position);
                let grab = i32::from(axis) - i32::from(divider.axis(Position::new(line.x, line.y)));
                self.workspace_drag = Some(WorkspaceDrag::Divider { divider, grab });
                return true;
            }
            for panel in [Panel::Files, Panel::Terminal] {
                if let Some((track, bar)) = self
                    .panel_scrollbar(panel)
                    .filter(|(track, _)| track.contains(position))
                {
                    let row = usize::from(position.y - track.y);
                    let grab = if bar.contains(row) {
                        row - bar.start
                    } else {
                        let grab = bar.length / 2;
                        self.set_panel_scroll(panel, bar.offset(row, grab));
                        grab
                    };
                    self.workspace_drag = Some(WorkspaceDrag::Scrollbar { panel, grab, row });
                    return true;
                }
            }
        }
        let release = kind == MouseEventKind::Up(MouseButton::Left);
        if !release && kind != MouseEventKind::Drag(MouseButton::Left) {
            return false;
        }
        let Some(mut drag) = self.workspace_drag.take() else {
            return false;
        };
        match &mut drag {
            WorkspaceDrag::Divider { divider, grab } => {
                let edge = (i32::from(divider.axis(position)) - *grab).clamp(0, i32::from(u16::MAX))
                    as u16;
                let line = self.workspace.layout.divider(*divider);
                if edge != divider.axis(Position::new(line.x, line.y)) {
                    self.workspace.resize_divider(*divider, edge);
                }
            }
            WorkspaceDrag::Scrollbar { panel, grab, row } => {
                if let Some((track, bar)) = self.panel_scrollbar(*panel) {
                    let pointer = usize::from(position.y.saturating_sub(track.y));
                    if pointer != *row {
                        self.set_panel_scroll(*panel, bar.offset(pointer, *grab));
                        *row = pointer;
                    }
                }
            }
        }
        if !release {
            self.workspace_drag = Some(drag);
        }
        true
    }

    pub fn mouse(&mut self, mouse: MouseEvent) {
        let y = usize::from(mouse.row);
        let position = (mouse.column, mouse.row).into();
        let wheel = match mouse.kind {
            MouseEventKind::ScrollUp => -3,
            MouseEventKind::ScrollDown => 3,
            _ => 0,
        };
        if matches!(mouse.kind, MouseEventKind::Down(_)) {
            self.shell_press = None;
            self.tab_drag = None;
            self.workspace_drag = None;
            self.drag = None;
        }
        if self.overlay.is_none() && self.workspace_mouse(mouse.kind, position) {
            return;
        }
        if self.overlay.is_none()
            && self.tab_drag.is_none()
            && self.workspace_drag.is_none()
            && self.drag.is_none()
            && self.shell_mouse(mouse)
        {
            return;
        }
        if wheel != 0 {
            match self.overlay.as_mut() {
                Some(Overlay::Help { offset }) => *offset = offset.saturating_add_signed(wheel),
                Some(Overlay::Menu { kind, index, .. }) => {
                    *index = index
                        .saturating_add_signed(wheel)
                        .min(kind.entries(self.workspace.split(), &self.shells).len() - 1)
                }
                Some(Overlay::Appearance(editor)) => {
                    editor.focus = editor
                        .focus
                        .saturating_add_signed(wheel.signum())
                        .min(appearance::FOCUS_COUNT - 1);
                }
                Some(Overlay::Prompt(prompt))
                    if self
                        .overlay_area
                        .is_some_and(|area| area.contains(position)) =>
                {
                    if let Some(completion) =
                        prompt.completion.as_mut().filter(|_| prompt.focus == 0)
                    {
                        completion.move_selection(wheel.signum());
                    }
                }
                Some(_) => {}
                None => {
                    if self
                        .workspace
                        .layout
                        .scrollbar(Panel::Terminal)
                        .contains(position)
                    {
                        if let Some(shell) = self.shells.active_mut() {
                            let offset = shell.screen().scrollback().saturating_add_signed(-wheel);
                            shell.scroll_history(offset);
                        }
                        return;
                    }
                    let region = self.workspace.layout.files;
                    if region.contains(position) {
                        self.files
                            .scroll(wheel, usize::from(region.height.saturating_sub(1)));
                        return;
                    }
                    let group = self
                        .workspace
                        .layout
                        .editors
                        .iter()
                        .position(|area| area.contains(position));
                    if let Some(group) = group {
                        let tab = self
                            .tabs
                            .get_mut(&self.workspace.groups[group].selected)
                            .unwrap();
                        tab.view.top = tab.view.shift(&tab.doc, tab.view.top, wheel);
                        tab.view.clamp_scroll(&tab.doc, tab.geo);
                        if group == self.workspace.active_group {
                            self.reveal = false;
                        }
                    }
                }
            }
            return;
        }
        let dragging = mouse.kind == MouseEventKind::Drag(MouseButton::Left);
        let release = mouse.kind == MouseEventKind::Up(MouseButton::Left);
        if dragging || release {
            if let Some(mut drag) = self.tab_drag.take() {
                drag.moved |= dragging
                    && (drag.start.0.abs_diff(mouse.column) >= 2
                        || drag.start.1.abs_diff(mouse.row) >= 2);
                drag.target = drag
                    .moved
                    .then(|| self.drop_target(mouse.column, mouse.row, drag.id))
                    .flatten();
                self.status = drag.target.map(|target| {
                    Status::info(match target.action {
                        Drop::Split(true) => "Split right",
                        Drop::Split(false) => "Split left",
                        Drop::Move(group, _) if group == self.group_of(drag.id) => "Reorder tab",
                        Drop::Move(..) => "Move tab to other group",
                    })
                });
                if dragging {
                    self.tab_drag = Some(drag);
                } else if let Some(target) = drag.target {
                    match target.action {
                        Drop::Split(right) => self.split_tab(drag.id, right),
                        Drop::Move(group, before) => self.move_tab(drag.id, group, before),
                    }
                    self.status = None;
                }
                return;
            }
        }
        if release {
            self.drag = None;
            return;
        }
        let down = mouse.kind == MouseEventKind::Down(MouseButton::Left);
        if down {
            let within = self
                .overlay_area
                .is_some_and(|area| area.contains(position));
            if let Some(hit) = self
                .hits
                .iter()
                .rev()
                .find(|hit| hit.area.contains(position))
                .copied()
            {
                let leave_menu = matches!(self.overlay, Some(Overlay::Menu { .. }))
                    && matches!(
                        hit.action,
                        Action::FileMenu
                            | Action::EditMenu
                            | Action::ViewMenu
                            | Action::Help
                            | Action::Tab(_)
                            | Action::CloseTabAt(_)
                            | Action::GroupTab(..)
                    );
                if self.overlay.is_none() || within || leave_menu {
                    match hit.action {
                        Action::Tab(id) => {
                            self.act(Action::Tab(id));
                            self.tab_drag = Some(TabDrag {
                                id,
                                start: (mouse.column, mouse.row),
                                moved: false,
                                target: None,
                            });
                        }
                        action => self.act(action),
                    }
                    self.click = None;
                    return;
                }
            }
            if self.overlay.is_some() {
                if within {
                    return;
                }
                let is_confirmation = matches!(self.overlay, Some(Overlay::Confirm { .. }));
                self.act(Action::CloseDialog);
                if is_confirmation {
                    return;
                }
            }
        }
        if down {
            let Some(group) = self
                .workspace
                .layout
                .editors
                .iter()
                .position(|area| area.contains(position))
            else {
                return;
            };
            let id = self.workspace.groups[group].selected;
            if id != self.active {
                self.switch(id);
            }
            self.workspace.focus = Focus::Editor;
        }
        let area = self.workspace.layout.editors[self.workspace.active_group];
        let x = usize::from(mouse.column.saturating_sub(area.x))
            .min(usize::from(area.width.saturating_sub(1)));
        let geo = self.tab().geo;
        if geo.rows == 0 {
            return;
        }
        let in_document = (geo.top..geo.top + geo.rows).contains(&y);
        if down && in_document && geo.scrollbar_columns().contains(&x) {
            let tab = self.tab_mut();
            if let Some(bar) = tab.view.scrollbar(&tab.doc, geo) {
                let row = y - geo.top;
                let grab = if (bar.start..bar.start + bar.length).contains(&row) {
                    row - bar.start
                } else {
                    let grab = bar.length / 2;
                    self.scroll_to_offset(bar.offset(row, grab));
                    grab
                };
                self.drag = Some(Drag::Scrollbar { grab, row });
                self.click = None;
                self.status = None;
                return;
            }
        }
        if down && in_document && geo.minimap_columns().contains(&x) {
            let tab_size = self.config.tab_size;
            let tab = self.tab_mut();
            if let Some(line) = tab
                .view
                .minimap(&tab.doc, geo, tab_size)
                .and_then(|map| map.line_at(y - geo.top))
            {
                tab.view.scroll_to_line(&tab.doc, geo, line);
                self.status = None;
                self.reveal = false;
            }
            self.drag = None;
            self.click = None;
            return;
        }
        if down && in_document {
            self.status = None;
            let now = Instant::now();
            let count = self
                .click
                .filter(|&(time, col, row, count)| {
                    now.duration_since(time) < Duration::from_millis(450)
                        && col == x
                        && row == y
                        && count < 3
                })
                .map_or(1, |(_, _, _, count)| count + 1);
            self.click = Some((now, x, y, count));
            let tab = self.tab_mut();
            let (row, cursor, word) = tab.view.hit(&tab.doc, geo, x, y);
            let shift = mouse.modifiers.contains(KeyModifiers::SHIFT);
            tab.view.affinity = Some(row);
            tab.view.preferred = None;
            self.drag = Some(match count {
                2 => {
                    let range = tab.doc.word_at(word);
                    tab.doc.select(Selection {
                        anchor: Some(range.start),
                        cursor: range.end,
                    });
                    Drag::Word(range.start, range.end)
                }
                3 => {
                    let range = Self::line_selection(&tab.doc, row);
                    tab.doc.select(Selection {
                        anchor: Some(range.start),
                        cursor: range.end,
                    });
                    Drag::Line(range.start, range.end)
                }
                _ => {
                    tab.doc.move_to(cursor, shift);
                    Drag::Character(tab.doc.selection().anchor.unwrap_or(cursor))
                }
            });
        } else if mouse.kind == MouseEventKind::Drag(MouseButton::Left) {
            let Some(drag) = self.drag else {
                return;
            };
            self.click = None;
            if let Drag::Scrollbar { grab, row } = drag {
                let new_row = y.saturating_sub(geo.top).min(geo.rows - 1);
                if new_row != row {
                    let tab = self.tab_mut();
                    if let Some(bar) = tab.view.scrollbar(&tab.doc, geo) {
                        self.scroll_to_offset(bar.offset(new_row, grab));
                        self.drag = Some(Drag::Scrollbar { grab, row: new_row });
                    }
                }
                return;
            }
            if !in_document {
                self.scroll(if y < geo.top { -1 } else { 1 });
            }
            let tab = self.tab_mut();
            let y = y.clamp(geo.top, geo.top + geo.rows - 1);
            let (row, cursor, word) = tab.view.hit(&tab.doc, geo, x, y);
            let (anchor, cursor) = match drag {
                Drag::Character(anchor) => (anchor, cursor),
                Drag::Word(start, end) => drag_range(start, end, tab.doc.word_at(word)),
                Drag::Line(start, end) => {
                    drag_range(start, end, Self::line_selection(&tab.doc, row))
                }
                Drag::Scrollbar { .. } => return,
            };
            tab.doc.select(Selection {
                anchor: Some(anchor),
                cursor,
            });
            tab.view.affinity = Some(row);
        }
    }

    pub fn dragging_scrollbar(&self) -> bool {
        matches!(self.drag, Some(Drag::Scrollbar { .. }))
    }

    pub fn recover(&self) -> String {
        self.tabs
            .values()
            .filter(|tab| tab.doc.dirty())
            .map(|tab| match disk::recover(&tab.doc) {
                Ok(path) => format!("\nRecovered {:?} to {path:?}", tab.name()),
                Err(error) => format!("\nCould not recover {:?} · {error}", tab.name()),
            })
            .collect()
    }
}

/// Describes an I/O error in the house style. Ferlie's own messages pass through;
/// the operating system's text is only the fallback.
pub fn plain_error(error: &io::Error) -> String {
    use io::ErrorKind;
    let text = error.to_string();
    if error.raw_os_error().is_none() {
        return text.trim_end_matches('.').to_owned();
    }
    match error.kind() {
        ErrorKind::NotFound => "Folder doesn't exist · check the path".into(),
        ErrorKind::PermissionDenied => "No permission for this path".into(),
        ErrorKind::IsADirectory => "That is a folder · enter a file name".into(),
        ErrorKind::NotADirectory => "Part of the path is a file, not a folder".into(),
        ErrorKind::ReadOnlyFilesystem => "The disk is read-only · use Save as elsewhere".into(),
        ErrorKind::StorageFull => "The disk is full".into(),
        _ => text.split(" (os error").next().unwrap_or(&text).to_owned(),
    }
}

/// Maps a byte offset through a literal replace-all. An offset inside a match
/// moves to the start of its replacement.
fn replaced_offset(text: &str, query: &str, replacement: &str, offset: usize) -> usize {
    let (mut removed, mut added, mut target) = (0, 0, offset);
    for (start, _) in text.match_indices(query) {
        if start >= offset {
            break;
        }
        if start + query.len() > offset {
            target = start;
            break;
        }
        removed += query.len();
        added += replacement.len();
    }
    target - removed + added
}

fn drag_range(start: usize, end: usize, range: Range<usize>) -> (usize, usize) {
    if range.start < start {
        (end, range.start)
    } else {
        (start, end.max(range.end))
    }
}

fn numbered_tab(key: KeyEvent) -> Option<usize> {
    if key.modifiers != TAB_MODIFIER || key.state.contains(KeyEventState::KEYPAD) {
        return None;
    }
    match key.code {
        KeyCode::Char(digit @ '1'..='9') => Some(digit as usize - '1' as usize),
        KeyCode::Char('0') => Some(9),
        _ => None,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn app(paths: Vec<PathBuf>) -> App {
        App::with_config(paths, None, Config::default(), None).unwrap()
    }

    #[test]
    fn reordering_and_moving_tabs_preserve_ids_and_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let paths = ["first", "second", "third"].map(|name| dir.path().join(name));
        let mut app = app(paths.clone().into());
        app.act(Action::Tab(1));
        app.paste_event("draft");
        app.act(Action::Reorder(false));
        assert_eq!(app.group().tabs, [1, 0, 2]);
        app.act(Action::Split(true));
        assert_eq!(app.workspace.groups[0].tabs, [0, 2]);
        assert_eq!(app.workspace.groups[1].tabs, [1]);
        app.act(Action::OtherGroup);
        app.open(&paths[1]).unwrap();
        assert_eq!(app.active, 1);
        assert_eq!(app.workspace.active_group, 1);
        assert_eq!(app.tab().doc.text().to_string(), "draft");
        app.act(Action::Undo);
        assert!(!app.tab().doc.dirty());
        app.act(Action::Redo);
        app.act(Action::JoinGroups);
        assert_eq!(app.group().tabs, [0, 2, 1]);
        assert_eq!(app.tab().doc.text().to_string(), "draft");
        assert_eq!(app.tabs.values().filter(|tab| tab.doc.dirty()).count(), 1);
    }

    #[test]
    fn replace_all_maps_offsets_through_each_replacement() {
        let text = "foo a foo b foo";
        assert_eq!(replaced_offset(text, "foo", "xy", 0), 0);
        assert_eq!(replaced_offset(text, "foo", "xy", 5), 4);
        assert_eq!(replaced_offset(text, "foo", "xy", 7), 5);
        assert_eq!(replaced_offset(text, "foo", "xy", 15), 12);
        assert_eq!(replaced_offset(text, "foo", "longer", 11), 17);
    }

    #[test]
    fn replace_all_keeps_the_caret_on_its_line() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("lines.txt");
        let source: String = (1..=200).map(|n| format!("line {n} foo\n")).collect();
        std::fs::write(&path, &source).unwrap();
        let mut app = app(vec![path]);
        app.tab_mut().doc.goto(5, 3);
        app.act(Action::Replace);
        app.paste_event("foo");
        app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        app.paste_event("bar");
        app.act(Action::Submit(2));
        let doc = &app.tab().doc;
        assert_eq!(doc.text().to_string(), source.replace("foo", "bar"));
        // Typing the query selected the match on line 5, so the caret stays after it.
        assert_eq!(doc.line(doc.cursor()), 4);
        assert_eq!(doc.column(), 11);
        app.act(Action::CloseDialog);
        assert!(app.tab_mut().doc.undo());
        assert_eq!(app.tab().doc.text().to_string(), source);
    }
}
