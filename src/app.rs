use crate::{
    appearance::{self, Setting},
    clipboard::Clipboard,
    config::Config,
    disk::{self, Location},
    document::{has_binary_control, Document, Edit, Selection, MAX_TEXT_BYTES},
    layout::{Geometry, Row, View},
    path_completion::{self, Completion},
    search::Search,
    syntax::Syntax,
};
use crossterm::event::{
    KeyCode, KeyEvent, KeyEventState, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ropey::Rope;
use std::{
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
}

impl Tab {
    fn new(doc: Document, location: Option<Location>) -> Self {
        Self {
            doc,
            location,
            view: View::default(),
            syntax: Syntax::default(),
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
    Tab(usize),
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
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    View,
}

impl Menu {
    pub fn entries(self) -> &'static [(&'static str, &'static str, Action)] {
        match self {
            Self::File => FILE_MENU,
            Self::Edit => EDIT_MENU,
            Self::View => VIEW_MENU,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    Stay,
    Close(usize),
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    Open,
    SaveAs(Pending),
    Goto,
    Find,
    Replace,
}

impl PromptKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Open => "Open file",
            Self::SaveAs(_) => "Save as",
            Self::Goto => "Go to line · line or line:column",
            Self::Find => "Find",
            Self::Replace => "Find and replace",
        }
    }
    /// Field labels. A single field is described by the title instead.
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Open | Self::SaveAs(_) => &["Path"],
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
            Self::Open => &["Open"],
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
        matches!(self, Self::Open | Self::SaveAs(_))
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
            completion.refresh(text, cursor, matches!(self.kind, PromptKind::SaveAs(_)));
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

pub struct App {
    pub tabs: Vec<Tab>,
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
            tabs: Vec::new(),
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
        for path in paths {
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
            app.tabs.push(Tab::blank());
        }
        app.active = 0;
        if let Some((line, col)) = position {
            app.tab_mut().doc.goto(line, col);
        }
        Ok(app)
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn open(&mut self, path: &Path) -> io::Result<()> {
        let (doc, location) = disk::open(path)?;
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
        if let Some(index) = self.tabs.iter().position(|tab| {
            tab.location
                .as_ref()
                .is_some_and(|opened| opened.same_target(&location))
        }) {
            self.active = index;
        } else {
            let tab = Tab::new(doc, Some(location));
            if self.tabs.len() == 1 && self.tab().location.is_none() && !self.tab().doc.dirty() {
                self.tabs[0] = tab;
            } else {
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
            }
        }
        self.search = Search::default();
        self.reveal = true;
        Ok(())
    }

    pub fn prepare(&mut self, width: u16, height: u16) {
        let dimensions = Geometry::new(
            width.into(),
            height.into(),
            self.tab().doc.text().len_lines(),
            self.config.line_numbers,
            self.tabs.len() > 1,
            self.config.mascot,
        );
        let tab = &mut self.tabs[self.active];
        let dimensions = tab.view.prepare(&tab.doc, dimensions, &self.config);
        let resized = dimensions != self.geo;
        self.geo = dimensions;
        if resized {
            tab.view.affinity = None;
            tab.view.preferred = None;
            if matches!(self.drag, Some(Drag::Scrollbar { .. })) {
                self.drag = None;
            }
        }
        let searching =
            matches!(&self.overlay, Some(Overlay::Prompt(prompt)) if prompt.kind.search());
        if self.reveal || resized {
            let mut viewport = self.geo;
            if let Some(Overlay::Prompt(prompt)) = &self.overlay {
                if prompt.kind.search() {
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
        if !searching {
            tab.view.clamp_scroll(&tab.doc, self.geo);
        }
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
        let page = self.geo.rows.saturating_sub(1).max(1) as isize;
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
        let tab = &mut self.tabs[self.active];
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
        let tab = &mut self.tabs[self.active];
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
        self.search.prepare(&self.tabs[self.active].doc);
    }

    fn submit(&mut self, mut prompt: Prompt, button: usize) {
        let text = &prompt.fields[0].text;
        let result = match prompt.kind {
            PromptKind::Open => self
                .open(&path_completion::expand(text))
                .map_err(|error| plain_error(&error)),
            PromptKind::SaveAs(pending) => {
                let path = path_completion::expand(text);
                let index = match pending {
                    Pending::Close(index) => index,
                    _ => self.active,
                };
                match disk::new_location(&path).and_then(|mut location| {
                    let tab = &mut self.tabs[index];
                    let result = disk::save(&mut tab.doc, &mut location)?;
                    tab.location = Some(location);
                    tab.syntax = Syntax::default();
                    Ok(result)
                }) {
                    Ok(result) => {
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
                Status::success(format!("Saved {}", self.tabs[index].name()))
            }
        });
    }

    fn save(&mut self, index: usize, pending: Pending) -> bool {
        let tab = &mut self.tabs[index];
        let Some(location) = tab.location.as_mut() else {
            self.begin_prompt(PromptKind::SaveAs(pending));
            return false;
        };
        match disk::save(&mut tab.doc, location) {
            Ok(result) => {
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
                if save && self.tabs[index].doc.dirty() && !self.save(index, pending) {
                    return;
                }
                self.tabs.remove(index);
                if self.tabs.is_empty() {
                    self.tabs.push(Tab::blank());
                }
                if self.active == index {
                    self.switch(index.min(self.tabs.len() - 1));
                } else if self.active > index {
                    self.active -= 1;
                }
            }
            Pending::Quit => {
                if save {
                    while let Some(index) = self.tabs.iter().position(|tab| tab.doc.dirty()) {
                        self.active = index;
                        if !self.save(index, pending) {
                            self.reveal = true;
                            return;
                        }
                    }
                }
                self.exiting = true;
            }
        }
    }

    fn confirm(&mut self, pending: Pending) {
        let dirty = match pending {
            Pending::Quit => self.tabs.iter().any(|tab| tab.doc.dirty()),
            Pending::Close(index) => self.tabs[index].doc.dirty(),
            Pending::Stay => false,
        };
        if dirty {
            self.overlay = Some(Overlay::Confirm { pending, index: 0 });
        } else {
            self.finish(pending, false);
        }
    }

    fn switch(&mut self, index: usize) {
        self.active = index;
        self.search = Search::default();
        self.edited();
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
            for tab in &mut self.tabs {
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
            Action::FileMenu | Action::EditMenu | Action::ViewMenu => {
                let kind = match action {
                    Action::FileMenu => Menu::File,
                    Action::EditMenu => Menu::Edit,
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
                self.tabs.push(Tab::blank());
                self.switch(self.tabs.len() - 1);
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
                } else if self.geo.can_show_minimap() {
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
            Action::PrevTab => self.switch((self.active + self.tabs.len() - 1) % self.tabs.len()),
            Action::NextTab => self.switch((self.active + 1) % self.tabs.len()),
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
                    if index < 2 {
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
                match key.code {
                    KeyCode::Left | KeyCode::BackTab => index = (index + 2) % 3,
                    KeyCode::Right | KeyCode::Tab => index = (index + 1) % 3,
                    KeyCode::Enter => {
                        if index < 2 {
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
                let entries = kind.entries();
                match key.code {
                    KeyCode::Left | KeyCode::Right => {
                        kind = match (kind, key.code == KeyCode::Right) {
                            (Menu::File, true) | (Menu::View, false) => Menu::Edit,
                            (Menu::Edit, true) | (Menu::File, false) => Menu::View,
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

    pub fn key(&mut self, key: KeyEvent) {
        self.status = None;
        self.click = None;
        self.drag = None;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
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
        if let Some(index) = numbered_tab(key) {
            if index < self.tabs.len() {
                self.act(Action::Tab(index));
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
        let geo = self.geo;
        let tab = self.tab_mut();
        tab.view.top = tab.view.shift(&tab.doc, tab.view.top, amount);
        tab.view.clamp_scroll(&tab.doc, geo);
        self.reveal = false;
    }

    fn scroll_to_offset(&mut self, offset: usize) {
        let geo = self.geo;
        let tab = self.tab_mut();
        tab.view.scroll_to_offset(&tab.doc, geo, offset);
        self.reveal = false;
    }

    pub fn mouse(&mut self, mouse: MouseEvent) {
        let (x, y) = (usize::from(mouse.column), usize::from(mouse.row));
        let position = (mouse.column, mouse.row).into();
        let wheel = match mouse.kind {
            MouseEventKind::ScrollUp => -3,
            MouseEventKind::ScrollDown => 3,
            _ => 0,
        };
        if wheel != 0 {
            match self.overlay.as_mut() {
                Some(Overlay::Help { offset }) => *offset = offset.saturating_add_signed(wheel),
                Some(Overlay::Menu { kind, index, .. }) => {
                    *index = index
                        .saturating_add_signed(wheel)
                        .min(kind.entries().len() - 1)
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
                None => self.scroll(wheel),
            }
            return;
        }
        if mouse.kind == MouseEventKind::Up(MouseButton::Left) {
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
                let change_menu = matches!(self.overlay, Some(Overlay::Menu { .. }))
                    && matches!(
                        hit.action,
                        Action::FileMenu | Action::EditMenu | Action::ViewMenu | Action::Help
                    );
                if self.overlay.is_none() || within || change_menu {
                    self.act(hit.action);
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
        let geo = self.geo;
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
            .iter()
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
