use crate::workspace::{Divider, Focus, Panel};
mod appearance;

const PATH_SUGGESTION_ROWS: usize = 6;

use crate::{
    app::{
        Action, App, Field, Hit, Menu, Overlay, Pending, Prompt, Status, Tone, NUMBERED_TAB_KEYS,
    },
    config::{Accent, Theme},
    layout::{Geometry, Minimap, MASCOT_HEADER_ROWS},
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Widget},
    Frame,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const BRAND_LABEL: &str = " Ferlie ";
/// The one-row mascot for short terminals, as in the Appearance preview.
const COMPACT_MASCOT: &str = "▄█▀█▀▄";
const MASCOT_PIXELS: [[u8; 8]; MASCOT_HEADER_ROWS * 2] = [
    *b"        ",
    *b"   +    ",
    *b"  ++oo  ",
    *b" +o o o ",
    *b"  oooo  ",
    *b"        ",
];

#[derive(Clone, Copy)]
enum Colors {
    Mono,
    Basic,
    Indexed,
    True,
}

impl Colors {
    fn detect(theme: Theme) -> Self {
        let term = std::env::var("TERM").unwrap_or_default();
        let colorterm = std::env::var("COLORTERM").unwrap_or_default();
        if theme == Theme::Mono {
            Self::Mono
        } else if matches!(colorterm.as_str(), "truecolor" | "24bit") || term.ends_with("-direct") {
            Self::True
        } else if term.contains("256color") {
            Self::Indexed
        } else {
            Self::Basic
        }
    }

    fn color(self, rgb: (u8, u8, u8), basic: Color) -> Color {
        let (r, g, b) = rgb;
        match self {
            Self::Mono => Color::Reset,
            Self::Basic => basic,
            Self::True => Color::Rgb(r, g, b),
            Self::Indexed => {
                let quantize = |v: u8| {
                    [0_u8, 95, 135, 175, 215, 255]
                        .iter()
                        .enumerate()
                        .min_by_key(|&(_, &candidate)| candidate.abs_diff(v))
                        .map_or(0, |(index, _)| index as u8)
                };
                let cube = (quantize(r), quantize(g), quantize(b));
                let average = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
                let grey = ((average.saturating_sub(8) + 5) / 10).min(23) as u8;
                let grey_rgb = grey * 10 + 8;
                let squared = |v: u8, w: u8| u32::from(v.abs_diff(w)).pow(2);
                let [red, green, blue] =
                    [cube.0, cube.1, cube.2].map(|i| [0, 95, 135, 175, 215, 255][usize::from(i)]);
                let grey_error = squared(r, grey_rgb) + squared(g, grey_rgb) + squared(b, grey_rgb);
                let cube_error = squared(r, red) + squared(g, green) + squared(b, blue);
                Color::Indexed(if grey_error < cube_error {
                    232 + grey
                } else {
                    16 + cube.0 * 36 + cube.1 * 6 + cube.2
                })
            }
        }
    }

    fn syntax(self, value: Color) -> Color {
        if let Color::Rgb(r, g, b) = value {
            // The terminal background is unknown in 16 colors. Magenta and red read on
            // both black and white, so keywords and literals keep a hue and the rest
            // uses the default ink.
            let basic = if r > g.saturating_add(35) && b > g {
                Color::Magenta
            } else if r > g.saturating_add(45)
                || g > r.saturating_add(12) && g > b.saturating_add(12)
            {
                Color::Red
            } else {
                Color::Reset
            };
            self.color((r, g, b), basic)
        } else {
            value
        }
    }
}

struct Palette {
    base: Style,
    bar: Style,
    filename: Style,
    brand_mark: Color,
    brand_highlight: Color,
    quiet: Style,
    muted: Color,
    current: Style,
    accent: Style,
    panel: Style,
    field: Style,
    selected: Style,
    matched: Style,
    current_match: Style,
    modified: Style,
    bracket: Style,
    warning: Style,
    colors: Colors,
    light: bool,
}

impl Palette {
    fn new(theme: Theme, accent: Accent) -> Self {
        let theme = theme.effective();
        Self::with_colors(theme, accent, Colors::detect(theme))
    }

    fn with_colors(theme: Theme, accent: Accent, colors: Colors) -> Self {
        let light = theme == Theme::Light;
        let c = |d, l, basic| colors.color(if light { l } else { d }, basic);
        let fg = c((220, 227, 236), (28, 38, 48), Color::Reset);
        let bg = c((17, 22, 30), (248, 249, 246), Color::Reset);
        // The 256-color greys are ten levels apart and would merge the dark line, bar,
        // and panel, so each surface takes its own step after the canvas (234).
        let stepped = matches!(colors, Colors::Indexed) && !light;
        let surface = |index, dark, light| {
            if stepped {
                Color::Indexed(index)
            } else {
                c(dark, light, Color::Reset)
            }
        };
        let bar = surface(236, (29, 37, 49), (227, 234, 232));
        let panel = surface(237, (40, 50, 64), (218, 228, 225));
        let current = surface(235, (31, 41, 56), (232, 238, 235));
        let quiet = c((143, 160, 181), (75, 96, 108), Color::Reset);
        let (dark_ink, light_ink, dark_selection, light_selection) = match accent {
            Accent::Teal => ((116, 224, 199), (14, 89, 73), (38, 99, 97), (25, 100, 87)),
            Accent::Blue => ((145, 196, 255), (31, 77, 149), (41, 79, 131), (41, 88, 152)),
            Accent::Violet => (
                (210, 178, 255),
                (94, 53, 147),
                (85, 60, 127),
                (101, 69, 149),
            ),
            Accent::Amber => ((255, 202, 114), (116, 65, 14), (104, 74, 34), (132, 79, 32)),
            Accent::Rose => ((255, 168, 192), (139, 43, 76), (115, 59, 83), (145, 59, 92)),
        };
        // 16-color terminals may have either background, so the accent becomes bold
        // default ink there instead of a hue that disappears on one of them.
        let accent = c(dark_ink, light_ink, Color::Reset);
        let brand_mark = c((47, 174, 176), (13, 108, 119), Color::Reset);
        let brand_highlight = c((132, 238, 222), (37, 151, 143), Color::Reset);
        // Coral and brick red stay clear of every accent, Amber included.
        let warning = c((255, 128, 112), (176, 38, 30), Color::Red);
        let selected = match colors {
            Colors::Mono | Colors::Basic => Style::default().add_modifier(Modifier::REVERSED),
            _ => Style::default()
                .fg(c((242, 255, 251), (255, 255, 255), Color::Reset))
                .bg(c(dark_selection, light_selection, Color::Reset)),
        };
        let matched = match colors {
            Colors::Mono | Colors::Basic => Style::default().add_modifier(Modifier::UNDERLINED),
            _ => Style::default()
                .fg(c((254, 228, 171), (77, 41, 12), Color::Reset))
                .bg(c((77, 60, 33), (247, 226, 158), Color::Reset)),
        };
        let current_match = match colors {
            Colors::Mono | Colors::Basic => {
                Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            }
            _ => Style::default()
                .fg(c((17, 22, 30), (28, 38, 48), Color::Reset))
                .bg(c((240, 196, 110), (214, 150, 40), Color::Reset))
                .add_modifier(Modifier::BOLD),
        };
        let modified = match colors {
            Colors::Mono | Colors::Basic => Style::default().add_modifier(Modifier::BOLD),
            _ => Style::default().fg(accent).add_modifier(Modifier::BOLD),
        };
        let filename = match colors {
            Colors::Mono | Colors::Basic => Style::default().add_modifier(Modifier::REVERSED),
            _ => Style::default()
                .fg(c((232, 247, 244), (20, 62, 54), Color::Reset))
                .bg(c((42, 63, 73), (198, 222, 216), Color::Reset)),
        }
        .add_modifier(Modifier::BOLD);
        let bar_style = Style::default().fg(fg).bg(bar);
        let base = Style::default().fg(fg).bg(bg);
        Self {
            base,
            bar: bar_style,
            filename,
            brand_mark,
            brand_highlight,
            quiet: Style::default().fg(quiet),
            muted: quiet,
            // Without a fill, the gutter marks the caret line instead of bold text.
            current: match colors {
                Colors::Mono | Colors::Basic => base,
                _ => base.bg(current),
            },
            accent: Style::default().fg(accent).add_modifier(Modifier::BOLD),
            panel: base.bg(panel),
            field: base,
            selected,
            matched,
            current_match,
            modified,
            bracket: Style::default()
                .fg(accent)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            warning: Style::default().fg(warning).add_modifier(Modifier::BOLD),
            colors,
            light,
        }
    }
}

const HELP: &[HelpGroup] = &[
    (
        "Editing",
        &[
            ("Click / drag", "Place caret / select"),
            ("Double / triple click", "Select word / line"),
            ("Shift+Arrow", "Extend selection"),
            ("Ctrl+A", "Select all"),
            ("Ctrl+C / X / V", "Copy / cut / paste"),
            ("Ctrl+Z / Y", "Undo / redo"),
        ],
    ),
    (
        "Moving",
        &[
            ("Ctrl+Left / Right", "Move by word"),
            ("Home / End", "Line start / end"),
            ("Ctrl+Home / End", "File start / end"),
            ("Page Up / Down", "Move by a screen"),
            ("Scrollbar", "Click / drag to scroll"),
        ],
    ),
    (
        "Files and tabs",
        &[
            ("Ctrl+O", "Open a file in a tab"),
            ("Ctrl+S", "Save · Save as in File"),
            ("Ctrl+Page Up / Down", "Switch tabs in the group"),
            ("Drag tab label", "Reorder or split at an edge"),
            ("Ctrl+B", "Show or hide the folder tree"),
            (NUMBERED_TAB_KEYS, "Jump to tab 1–10"),
            ("Ctrl+Q", "Quit"),
        ],
    ),
    (
        "Search",
        &[
            ("Ctrl+F", "Find"),
            ("Enter / F3", "Next match"),
            ("Shift+Enter / Shift+F3", "Previous match"),
            ("F4 / Ctrl+H", "Find and replace"),
            ("Ctrl+G", "Go to line:column"),
        ],
    ),
    (
        "View and terminal",
        &[
            ("F10", "Open the menus"),
            ("F6", "Appearance"),
            ("View → Minimap", "File overview"),
            ("F2", "Toggle mouse capture"),
            ("Ctrl+J", "Open or hide the shell panel"),
            ("F10 in shell", "Ferlie menu · Focus editor"),
            ("Terminal Paste", "Paste over SSH"),
            ("F1 / Esc", "Help / close dialog"),
        ],
    ),
];

fn rect(x: usize, y: usize, width: usize, height: usize) -> Rect {
    Rect::new(x as u16, y as u16, width as u16, height as u16)
}

fn fill(buffer: &mut Buffer, area: Rect, style: Style) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.reset();
                cell.set_style(style);
            }
        }
    }
}

fn clean(text: &str) -> std::borrow::Cow<'_, str> {
    if text.chars().any(char::is_control) {
        text.chars()
            .map(|ch| if ch.is_control() { '�' } else { ch })
            .collect::<String>()
            .into()
    } else {
        text.into()
    }
}

fn put(buffer: &mut Buffer, x: usize, y: usize, width: usize, text: &str, style: Style) -> usize {
    if width == 0 {
        return 0;
    }
    let text = clean(text);
    let (end, _) = buffer.set_stringn(x as u16, y as u16, text.as_ref(), width, style);
    usize::from(end).saturating_sub(x)
}

fn clipped(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.into();
    }
    if width == 0 {
        return String::new();
    }
    let mut remaining = width - 1;
    let mut value = String::new();
    for g in text.graphemes(true) {
        let cells = g.width();
        if cells > remaining {
            break;
        }
        value.push_str(g);
        remaining -= cells;
    }
    value.push('…');
    value
}

fn hit(hits: &mut Vec<Hit>, x: usize, y: usize, width: usize, action: Action) {
    if width > 0 {
        hits.push(Hit {
            area: rect(x, y, width, 1),
            action,
        });
    }
}

fn draw_mascot(buffer: &mut Buffer, x: usize, y: usize, palette: &Palette) {
    let ink = |pixel| match pixel {
        b'+' => Some(palette.brand_highlight),
        b'o' => Some(palette.brand_mark),
        _ => None,
    };

    // Each terminal cell paints two vertical pixels of the sprite.
    let (row_pairs, _) = MASCOT_PIXELS.as_chunks::<2>();
    for (row, [top, bottom]) in row_pairs.iter().enumerate() {
        for (column, (&upper, &lower)) in top.iter().zip(bottom).enumerate() {
            let bar = palette.bar;
            let (symbol, style) = match (ink(upper), ink(lower)) {
                (Some(upper), Some(lower)) if upper == lower => ("█", bar.fg(upper)),
                (Some(upper), Some(lower)) => ("▀", bar.fg(upper).bg(lower)),
                (Some(upper), None) => ("▀", bar.fg(upper)),
                (None, Some(lower)) => ("▄", bar.fg(lower)),
                (None, None) => continue,
            };
            put(buffer, x + column, y + row, 1, symbol, style);
        }
    }
}

/// Clips from the start so the end of a path stays visible: `…/src/`.
fn clipped_left(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.into();
    }
    if width == 0 {
        return String::new();
    }
    let mut remaining = width - 1;
    let mut tail = Vec::new();
    for g in text.graphemes(true).rev() {
        let cells = g.width();
        if cells > remaining {
            break;
        }
        remaining -= cells;
        tail.push(g);
    }
    tail.reverse();
    format!("…{}", tail.concat())
}

/// The active file's folder with the home directory shortened to `~`.
fn folder_label(tab: &crate::app::Tab) -> Option<String> {
    let parent = tab.location.as_ref()?.display.parent()?;
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .filter(|home| home.components().count() > 1);
    let text = match home
        .as_deref()
        .and_then(|home| parent.strip_prefix(home).ok())
    {
        Some(rest) if rest.as_os_str().is_empty() => "~/".to_owned(),
        Some(rest) => format!("~/{}/", rest.to_string_lossy()),
        None => {
            let text = parent.to_string_lossy();
            if text.ends_with('/') {
                text.into_owned()
            } else {
                format!("{text}/")
            }
        }
    };
    Some(clean(&text).into_owned())
}

fn draw_header(buffer: &mut Buffer, app: &mut App, palette: &Palette) {
    let width = app.geo.width;
    let header = app.geo.header;
    let title_row = header / 2;
    fill(buffer, rect(0, 0, width, header), palette.bar);

    // Menus sit at the right edge. A narrow bar drops the least important first and
    // finally collapses into one label that opens File.
    let open = match &app.overlay {
        Some(Overlay::Menu { kind, .. }) => Some(Some(*kind)),
        Some(Overlay::Help { .. }) => Some(None),
        _ => None,
    };
    let menus = [
        (" File ", Action::FileMenu, Some(Menu::File)),
        (" Edit ", Action::EditMenu, Some(Menu::Edit)),
        (" View ", Action::ViewMenu, Some(Menu::View)),
        (" Help ", Action::Help, None),
    ];
    let menus_width = |count: usize| {
        menus[..count]
            .iter()
            .map(|(label, ..)| label.len())
            .sum::<usize>()
    };
    let mut shown = menus.len();
    while shown > 0 && menus_width(shown) + 8 > width {
        shown -= 1;
    }
    let mut limit = width;
    if shown > 0 {
        limit = width - menus_width(shown);
        let mut x = limit;
        for &(label, action, kind) in &menus[..shown] {
            let style = if open == Some(kind) {
                palette.bar.patch(palette.selected)
            } else {
                palette.bar
            };
            put(buffer, x, title_row, label.len(), label, style);
            hit(&mut app.hits, x, title_row, label.len(), action);
            x += label.len();
        }
    } else if width >= 14 {
        limit = width - 6;
        let style = if matches!(open, Some(Some(_))) {
            palette.bar.patch(palette.selected)
        } else {
            palette.bar
        };
        put(buffer, limit, title_row, 6, " Menu ", style);
        hit(&mut app.hits, limit, title_row, 6, Action::FileMenu);
    }

    let mut start = usize::from(limit > 4);
    if limit >= 24 {
        let brand = put(
            buffer,
            0,
            title_row,
            limit,
            BRAND_LABEL,
            palette.bar.patch(palette.accent),
        );
        start = brand + 1;
        if header == MASCOT_HEADER_ROWS {
            draw_mascot(buffer, brand, 0, palette);
            start = brand + MASCOT_PIXELS[0].len() + 1;
        } else if app.config.mascot && limit >= 36 {
            put(
                buffer,
                brand,
                title_row,
                6,
                COMPACT_MASCOT,
                palette.bar.fg(palette.brand_mark),
            );
            start = brand + COMPACT_MASCOT.width() + 2;
        }
    }

    // The title reads like a path: the folder in muted ink, then the filename.
    // While the tab bar shows the name, only the folder is repeated here.
    if width >= 78 {
        for (label, action) in [(" Terminal ", Action::Terminal), (" Files ", Action::Files)] {
            limit -= label.len();
            put(
                buffer,
                limit,
                title_row,
                label.len(),
                label,
                palette.bar.patch(palette.accent),
            );
            hit(&mut app.hits, limit, title_row, label.len(), action);
        }
    }
    let tab = app.tab();
    let tabs_visible = app.geo.top > header && width >= 7;
    // Menu labels carry their own leading space, which is the gap before them.
    let end = limit;
    let available = end.saturating_sub(start);
    let folder = folder_label(tab);
    let mut x = start;
    if tabs_visible {
        if let Some(folder) = folder {
            let text = clipped_left(&folder, available);
            put(
                buffer,
                x,
                title_row,
                available,
                &text,
                palette.bar.patch(palette.quiet),
            );
        }
    } else {
        let close_width = if available >= 3 { 2 } else { 0 };
        let name = tab.name();
        let name = clean(&name);
        let dirty_width = 2 * usize::from(available - close_width >= name.width() + 2);
        let text_room = available - dirty_width - close_width;
        let name = clipped(&name, text_room);
        let name_width = name.width();
        let padding = usize::from(name_width > 0 && name_width + 2 <= text_room);
        let label_width = name_width + dirty_width + close_width + 2 * padding;
        let folder_room = available
            .saturating_sub(label_width + 1)
            .min(available * 2 / 5);
        if let Some(folder) = folder.filter(|_| folder_room >= 6) {
            let text = clipped_left(&folder, folder_room);
            x += put(
                buffer,
                x,
                title_row,
                folder_room,
                &text,
                palette.bar.patch(palette.quiet),
            ) + 1;
        }
        fill(buffer, rect(x, title_row, label_width, 1), palette.filename);
        put(
            buffer,
            x + padding,
            title_row,
            name_width,
            &name,
            palette.filename,
        );
        if tab.doc.dirty() && dirty_width > 0 {
            put(
                buffer,
                x + padding + name_width + 1,
                title_row,
                1,
                "●",
                palette.filename.patch(palette.modified),
            );
        }
        if close_width > 0 {
            let close_x = x + padding + name_width + dirty_width;
            put(
                buffer,
                close_x,
                title_row,
                close_width,
                " ×",
                palette.filename,
            );
            if tab.doc.dirty() && dirty_width == 0 {
                put(
                    buffer,
                    close_x,
                    title_row,
                    1,
                    "●",
                    palette.filename.patch(palette.modified),
                );
            }
            hit(
                &mut app.hits,
                close_x,
                title_row,
                close_width,
                Action::CloseTabAt(app.active),
            );
        }
    }
}

/// Tabs are as wide as their names. The visible window grows around the active tab
/// one neighbour at a time, so it keeps context on both sides when it can.
fn draw_tabs(buffer: &mut Buffer, app: &mut App, palette: &Palette, group: usize, area: Rect) {
    const MAX_NAME: usize = 24;
    let y = usize::from(area.y);
    let origin = usize::from(area.x);
    let width = usize::from(area.right());
    let group_index = group;
    let group = &app.workspace.groups[group];
    let count = group.tabs.len();
    let active = group
        .tabs
        .iter()
        .position(|&id| id == group.selected)
        .unwrap();
    let name = |index: usize| clean(&app.tabs[&group.tabs[index]].name()).into_owned();
    let dirty = |index: usize| app.tabs[&group.tabs[index]].doc.dirty();
    fill(
        buffer,
        rect(origin, y, usize::from(area.width), 1),
        palette.bar,
    );
    // Reserve the dirty marker on every tab so editing cannot shift click targets.
    let natural = |index: usize| name(index).width().min(MAX_NAME) + 6;
    let arrows =
        |first: usize, last: usize| 2 * usize::from(first > 0) + 2 * usize::from(last < count);
    let room = usize::from(area.width) - 1;
    let (mut first, mut last) = (active, active + 1);
    let mut used = natural(active);
    loop {
        let mut grew = false;
        if last < count && used + natural(last) + arrows(first, last + 1) <= room {
            used += natural(last);
            last += 1;
            grew = true;
        }
        if first > 0 && used + natural(first - 1) + arrows(first - 1, last) <= room {
            first -= 1;
            used += natural(first);
            grew = true;
        }
        if !grew {
            break;
        }
    }
    // Clip the active label before taking space from overflow and close controls.
    let compact = used + arrows(first, last) > room;
    let arrow_width = if compact && room < 10 { 1 } else { 2 };
    let close_label = if compact { "× " } else { " × " };
    let tab_room = room - arrows(first, last) / 2 * arrow_width;
    let marker_width = if compact && tab_room < 6 { 0 } else { 2 };
    let mut x = origin + 1;
    if app.workspace.split() && group.selected == app.active && app.workspace.focus == Focus::Editor
    {
        put(buffer, origin, y, 1, "▸", palette.bar.patch(palette.accent));
    }
    if first > 0 {
        put(
            buffer,
            x,
            y,
            arrow_width,
            "‹ ",
            palette.bar.patch(palette.quiet),
        );
        hit(
            &mut app.hits,
            x,
            y,
            arrow_width,
            Action::GroupTab(group_index, false),
        );
        x += arrow_width;
    }
    for (index, &id) in group.tabs.iter().enumerate().take(last).skip(first) {
        let (style, close) = if index == active {
            (
                palette.base.patch(palette.accent),
                palette.base.patch(palette.accent),
            )
        } else {
            (
                palette.bar.patch(palette.quiet),
                palette.bar.patch(palette.quiet),
            )
        };
        let marker = match (marker_width, dirty(index)) {
            (0, _) => "",
            (_, true) => " ●",
            (_, false) => "  ",
        };
        let budget = if compact {
            tab_room.saturating_sub(1 + close_label.width() + marker_width)
        } else {
            MAX_NAME
        };
        let name = clipped(&name(index), budget);
        let label = format!(" {name}{marker}");
        let drawn = put(buffer, x, y, width - x, &label, style);
        hit(&mut app.hits, x, y, drawn, Action::Tab(id));
        x += drawn;
        let drawn = put(buffer, x, y, width - x, close_label, close);
        hit(&mut app.hits, x, y, drawn.min(3), Action::CloseTabAt(id));
        x += drawn;
    }
    if last < count {
        put(
            buffer,
            x,
            y,
            arrow_width,
            "› ",
            palette.bar.patch(palette.quiet),
        );
        hit(
            &mut app.hits,
            x,
            y,
            arrow_width,
            Action::GroupTab(group_index, true),
        );
    }
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

fn draw_minimap(
    buffer: &mut Buffer,
    geo: Geometry,
    origin: usize,
    palette: &Palette,
    map: &Minimap,
    visible: Range<usize>,
) {
    let columns = geo.minimap_columns();
    for (row, dots) in map.dots.iter().enumerate() {
        let y = geo.top + row;
        let style = if overlaps(&visible, &map.lines_at(row)) {
            match palette.colors {
                Colors::Mono | Colors::Basic => palette.bar.patch(palette.selected),
                _ => palette.panel.patch(palette.accent),
            }
        } else {
            palette.bar.patch(palette.quiet)
        };
        fill(
            buffer,
            rect(origin + columns.start, y, columns.len(), 1),
            style,
        );
        put(buffer, origin + columns.start, y, 1, "│", style);
        for (index, &dots) in dots.iter().enumerate().filter(|(_, dots)| **dots != 0) {
            let symbol = char::from_u32(0x2800 + u32::from(dots)).expect("Braille pattern");
            put(
                buffer,
                origin + columns.start + 1 + index,
                y,
                1,
                symbol.encode_utf8(&mut [0; 4]),
                style,
            );
        }
    }
}

fn draw_document(
    buffer: &mut Buffer,
    app: &mut App,
    palette: &Palette,
    id: usize,
    origin: usize,
) -> Option<(u16, u16)> {
    let single_tab = app.workspace.groups[1].tabs.is_empty()
        && app.workspace.groups[0].tabs.len() == 1
        && origin == 0
        && app.workspace.layout.files.is_empty()
        && app.workspace.layout.terminal.is_empty();
    let active = id == app.active;
    let dragging = active && app.dragging_scrollbar();
    let tab = app.tabs.get_mut(&id).unwrap();
    let geo = tab.geo;
    let (caret, caret_x) = tab.view.caret(&tab.doc);
    let rows = tab.view.rows(&tab.doc, geo.rows);
    let visible = rows
        .first()
        .zip(rows.last())
        .map_or(0..0, |(first, last)| first.line..last.line + 1);
    let horizontal = tab.view.left;
    let selected = tab.doc.selection().range();
    let brackets = tab.doc.matching_brackets();
    let query = match &app.overlay {
        Some(Overlay::Prompt(prompt)) if active && prompt.kind.search() => {
            prompt.fields[0].text.as_str()
        }
        _ => "",
    };
    // While Find is open, the selection is the current match and gets its own style.
    let selection_ink = if !query.is_empty()
        && selected.len() == query.chars().count()
        && tab.doc.text().slice(selected.clone()) == query
    {
        palette.current_match
    } else {
        palette.selected
    };
    let unfilled = matches!(palette.colors, Colors::Mono | Colors::Basic);
    let syntax_enabled = app.config.syntax && !matches!(palette.colors, Colors::Mono);
    if let Some(last) = rows.last().filter(|_| syntax_enabled) {
        let path = tab.location.as_ref().map(|loc| loc.display.as_path());
        tab.syntax.prepare(
            &tab.doc,
            path,
            tab.view.top.line,
            last.line,
            app.config.theme,
        );
    }
    let mut cursor = None;
    for (index, row) in rows.into_iter().enumerate() {
        let y = index + geo.top;
        let style = if app.config.highlight_line && row.line == caret.line {
            palette.current
        } else {
            palette.base
        };
        fill(buffer, rect(origin, y, geo.width, 1), style);
        if geo.gutter > 0 {
            let label = if row.part == 0 {
                (row.line + 1).to_string()
            } else {
                "↳".into()
            };
            let x = geo.gutter.saturating_sub(label.width() + 2);
            let ink = if row == caret {
                palette.accent
            } else {
                palette.quiet
            };
            put(
                buffer,
                origin + x,
                y,
                geo.gutter - x,
                &label,
                style.patch(ink),
            );
            if row == caret && unfilled && app.config.highlight_line && x > 0 {
                put(buffer, origin, y, 1, "▸", style.patch(palette.accent));
            }
        }
        let line = tab.view.line(&tab.doc, row.line);
        let left = if line.unwrapped() { horizontal } else { 0 };
        let right = left + geo.text_width();
        let end = line.end(row.part);
        let base_byte = tab.doc.text().char_to_byte(line.first());
        let mut remaining = line
            .glyphs_from(row.part, left)
            .skip_while(|glyph| glyph.x + glyph.width <= left)
            .peekable();
        let mut glyphs = Vec::new();
        while let Some(glyph) = remaining.next_if(|glyph| glyph.x < right) {
            glyphs.push(glyph);
        }
        // Without wrapping, muted ‹ and › show that a line continues off screen.
        let clipped_end = line.unwrapped()
            && (remaining.peek().is_some()
                || glyphs
                    .last()
                    .is_some_and(|glyph| glyph.x + glyph.width > right));
        let clipped_start =
            line.unwrapped() && left > 0 && line.start(row.part) < line.end(row.part);
        let matches = match (glyphs.first(), glyphs.last()) {
            (Some(first), Some(last))
                if !query.is_empty()
                    && base_byte + last.byte + last.bytes <= app.search.text.len() =>
            {
                let visible = base_byte + first.byte..base_byte + last.byte + last.bytes;
                app.search.visible(query, visible)
            }
            _ => Vec::new(),
        };
        let mut matches = matches.into_iter().peekable();
        let syntax = if syntax_enabled {
            tab.syntax.line(row.line)
        } else {
            &[]
        };
        let mut syntax = syntax.iter().peekable();
        let end_x = glyphs
            .last()
            .filter(|glyph| glyph.chars.end == end)
            .map(|glyph| glyph.x + glyph.width)
            .or_else(|| (line.start(row.part) == end).then_some(0));
        for glyph in glyphs {
            let glyph_end = glyph.x + glyph.width;
            let byte = base_byte + glyph.byte;
            while matches.peek().is_some_and(|range| range.end <= byte) {
                matches.next();
            }
            while syntax
                .peek()
                .is_some_and(|(range, _)| range.end <= glyph.byte)
            {
                syntax.next();
            }
            let mut ink = style;
            if let Some((_, color)) = syntax.peek().filter(|(range, _)| range.start <= glyph.byte) {
                ink = ink.fg(palette.colors.syntax(*color));
            }
            if matches
                .peek()
                .is_some_and(|range| range.start < byte + glyph.bytes)
            {
                ink = ink.patch(palette.matched);
            }
            if brackets.is_some_and(|(a, b)| glyph.chars.contains(&a) || glyph.chars.contains(&b)) {
                ink = ink.patch(palette.bracket);
            }
            if overlaps(&selected, &glyph.chars) {
                ink = ink.patch(selection_ink);
            }
            let col = origin + geo.gutter + glyph.x.saturating_sub(left);
            let available = glyph_end.min(right) - glyph.x.max(left);
            if glyph.text.is_empty() || glyph.x < left || glyph_end > right {
                fill(buffer, rect(col, y, available, 1), ink);
            } else {
                put(buffer, col, y, available, glyph.text, ink);
            }
        }
        if row.part + 1 == line.parts()
            && selected.contains(&end)
            && end < tab.doc.text().len_chars()
        {
            if let Some(x) = end_x.filter(|x| (left..right).contains(x)) {
                fill(
                    buffer,
                    rect(origin + geo.gutter + x - left, y, 1, 1),
                    style.patch(palette.selected),
                );
            }
        }
        if clipped_start && geo.gutter > 1 {
            put(
                buffer,
                origin + geo.gutter - 1,
                y,
                1,
                "‹",
                style.patch(palette.quiet),
            );
        }
        if clipped_end {
            put(
                buffer,
                origin + geo.gutter + geo.text_width() - 1,
                y,
                1,
                "›",
                style.patch(palette.quiet),
            );
        }
        if row == caret && (left..right).contains(&caret_x) {
            cursor = Some(((origin + geo.gutter + caret_x - left) as u16, y as u16));
        }
    }
    let blank = single_tab
        && tab.location.is_none()
        && !tab.doc.dirty()
        && tab.doc.text().len_chars() == 0
        && app.overlay.is_none();
    if blank {
        draw_empty_state(buffer, &mut app.hits, geo, palette);
    }
    if let Some(map) = tab.view.minimap(&tab.doc, geo, app.config.tab_size) {
        draw_minimap(buffer, geo, origin, palette, map, visible);
    }
    if let Some(bar) = tab.view.scrollbar(&tab.doc, geo) {
        let columns = geo.scrollbar_columns();
        // A quiet thumb on a thin track. It brightens to the accent while dragged.
        // The hit area stays two columns wide.
        let (thumb, track) = if columns.len() == 2 {
            (" █", " │")
        } else {
            ("█", "│")
        };
        let thumb_ink = if dragging {
            palette.accent
        } else {
            palette.quiet
        };
        fill(
            buffer,
            rect(origin + columns.start, geo.top, columns.len(), geo.rows),
            palette.bar,
        );
        for row in 0..geo.rows {
            let (symbol, ink) = if (bar.start..bar.start + bar.length).contains(&row) {
                (thumb, thumb_ink)
            } else {
                (track, palette.quiet)
            };
            put(
                buffer,
                origin + columns.start,
                geo.top + row,
                columns.len(),
                symbol,
                palette.bar.patch(ink),
            );
        }
    }
    cursor
}

/// Two quiet lines on a blank first launch. They vanish with the first edit.
fn draw_empty_state(buffer: &mut Buffer, hits: &mut Vec<Hit>, geo: Geometry, palette: &Palette) {
    let width = geo.text_width();
    if geo.rows < 5 || width < 36 {
        return;
    }
    let y = geo.top + geo.rows / 2 - 1;
    let intro = "Start typing, or open a file";
    put(
        buffer,
        geo.gutter + (width - intro.width()) / 2,
        y,
        intro.width(),
        intro,
        palette.base.patch(palette.quiet),
    );
    let items = [
        ("Ctrl+O ", "Open", Action::Open),
        ("F10 ", "Menus", Action::FileMenu),
        ("F1 ", "Help", Action::Help),
    ];
    let total = items
        .iter()
        .map(|(key, label, _)| key.len() + label.len())
        .sum::<usize>()
        + 3 * (items.len() - 1);
    let mut x = geo.gutter + (width - total) / 2;
    for (index, (key, label, action)) in items.into_iter().enumerate() {
        if index > 0 {
            x += put(
                buffer,
                x,
                y + 1,
                3,
                " · ",
                palette.base.patch(palette.quiet),
            );
        }
        let start = x;
        x += put(
            buffer,
            x,
            y + 1,
            key.len(),
            key,
            palette.base.patch(palette.accent),
        );
        x += put(
            buffer,
            x,
            y + 1,
            label.len(),
            label,
            palette.base.patch(palette.quiet),
        );
        hit(hits, start, y + 1, x - start, action);
    }
}

fn footer_button(
    buffer: &mut Buffer,
    hits: &mut Vec<Hit>,
    (x, y): (usize, usize),
    shortcut: &str,
    label: &str,
    action: Action,
    palette: &Palette,
) -> usize {
    let key_width = put(
        buffer,
        x,
        y,
        shortcut.len(),
        shortcut,
        palette.bar.patch(palette.accent),
    );
    let label_width = put(buffer, x + key_width, y, label.len(), label, palette.bar);
    let width = key_width + label_width;
    hit(hits, x, y, width, action);
    width
}

/// The message with a glyph for its tone, so color is never the only signal.
fn status_line(status: &Status, palette: &Palette) -> (String, Style) {
    match status.tone {
        Tone::Info => (status.text.clone(), palette.bar),
        Tone::Success => (
            format!("✓ {}", status.text),
            palette.bar.patch(palette.accent),
        ),
        Tone::Warning => (
            format!("! {}", status.text),
            palette.bar.patch(palette.warning),
        ),
    }
}

/// The footer has two groups. Actions on the left give way to a status message;
/// Quit and the file facts on the right stay put.
fn draw_footer(buffer: &mut Buffer, app: &mut App, palette: &Palette) {
    const GAP: usize = 3;
    let width = app.geo.width;
    let y = app.geo.height - 1;
    fill(buffer, rect(0, y, width, 1), palette.bar);
    let x0 = usize::from(width > 4);
    let status = app
        .status
        .as_ref()
        .map(|status| status_line(status, palette));
    if width < 24 || app.geo.height < 6 {
        let (text, style) = status.unwrap_or_else(|| {
            let text = if width >= 33 {
                "Enlarge to 40×12 · Ctrl+Q quits"
            } else if width >= 17 {
                "Enlarge to 40×12"
            } else {
                "Too small"
            };
            (text.into(), palette.bar.patch(palette.quiet))
        });
        put(
            buffer,
            x0,
            y,
            width - x0,
            &clipped(&clean(&text), width - x0),
            style,
        );
        return;
    }
    if app.workspace.focus == Focus::Shell {
        let (message, style) = status.unwrap_or_else(|| {
            (
                "Ctrl+J Hide terminal · F10 Menu".into(),
                palette.bar.patch(palette.quiet),
            )
        });
        put(
            buffer,
            x0,
            y,
            width - x0,
            &clipped(&clean(&message), width - x0),
            style,
        );
        return;
    }
    let tab = app.tabs.get_mut(&app.active).unwrap();
    let column = tab.view.column(&tab.doc);
    let tab = app.tab();
    let position = format!("Ln {}  Col {}", tab.doc.line(tab.doc.cursor()) + 1, column);
    let mut info = if tab.doc.crlf {
        format!("CRLF  {position}")
    } else {
        position.clone()
    };
    if tab.doc.bom {
        info = format!("UTF-8 BOM  {info}");
    }
    if tab.read_only() {
        info = format!("Read-only  {info}");
    }
    let actions = [
        ("Ctrl+S ", "Save", Action::Save),
        ("Ctrl+F ", "Find", Action::Find),
        ("F1 ", "Help", Action::Help),
    ];
    let quit = ("Ctrl+Q ", "Quit");
    // Give up the least important pieces first: key names, Find, Help, Save.
    let sets: [&[usize]; 4] = [&[0, 1, 2], &[0, 2], &[0], &[]];
    let mut layout = None;
    'fit: for info in [info.clone(), position.clone()] {
        for set in sets {
            for keys in [true, false] {
                let inner = if keys { 3 } else { 2 };
                let quit_width = quit.1.len() + if keys { quit.0.len() } else { 0 };
                let left = set
                    .iter()
                    .map(|&i| actions[i].1.len() + if keys { actions[i].0.len() } else { 0 })
                    .sum::<usize>()
                    + inner * set.len().saturating_sub(1);
                let needed = x0
                    + left
                    + if left > 0 { GAP } else { 0 }
                    + quit_width
                    + GAP
                    + info.width()
                    + 1;
                if needed <= width {
                    layout = Some((info, keys, set, inner));
                    break 'fit;
                }
            }
        }
    }
    let Some((info, keys, set, inner)) = layout else {
        if let Some((text, style)) = status {
            put(
                buffer,
                x0,
                y,
                width - x0,
                &clipped(&clean(&text), width - x0),
                style,
            );
        } else if position.width() < width {
            let x = width - position.width() - 1;
            put(
                buffer,
                x,
                y,
                position.width(),
                &position,
                palette.bar.patch(palette.quiet),
            );
        }
        return;
    };
    let info_x = width - info.width() - 1;
    let quit_key = if keys { quit.0 } else { "" };
    let quit_x = info_x - GAP - quit_key.len() - quit.1.len();
    if let Some((text, style)) = status {
        let room = quit_x.saturating_sub(x0 + GAP);
        if text.width() > room {
            // A long message takes the whole footer so it stays readable.
            put(
                buffer,
                x0,
                y,
                width - x0,
                &clipped(&clean(&text), width - x0),
                style,
            );
            return;
        }
        put(buffer, x0, y, room, &text, style);
    } else {
        let mut x = x0;
        for (index, &(key, label, action)) in actions.iter().enumerate() {
            if set.contains(&index) {
                let key = if keys { key } else { "" };
                x += footer_button(buffer, &mut app.hits, (x, y), key, label, action, palette)
                    + inner;
            }
        }
    }
    footer_button(
        buffer,
        &mut app.hits,
        (quit_x, y),
        quit_key,
        quit.1,
        Action::Quit,
        palette,
    );
    put(
        buffer,
        info_x,
        y,
        info.width(),
        &info,
        palette.bar.patch(palette.quiet),
    );
}

struct Dialog<'a> {
    buffer: &'a mut Buffer,
    hits: &'a mut Vec<Hit>,
    area: Rect,
    palette: &'a Palette,
}

impl Dialog<'_> {
    fn text(&mut self, x: usize, y: usize, text: &str, style: Style) -> usize {
        let (width, height) = (usize::from(self.area.width), usize::from(self.area.height));
        if x >= width || y >= height {
            return 0;
        }
        put(
            self.buffer,
            usize::from(self.area.x) + x,
            usize::from(self.area.y) + y,
            width - x,
            text,
            self.palette.panel.patch(style),
        )
    }

    fn hit(&mut self, x: usize, y: usize, width: usize, action: Action) {
        if y >= usize::from(self.area.height) {
            return;
        }
        hit(
            self.hits,
            usize::from(self.area.x) + x,
            usize::from(self.area.y) + y,
            width.min(usize::from(self.area.width).saturating_sub(x)),
            action,
        );
    }

    fn title(&mut self, title: &str) {
        self.title_aside(title, "");
    }

    /// The title row: the title in accent, then an optional muted note such as a
    /// match count, then Esc. Returns where the note starts.
    fn title_aside(&mut self, title: &str, aside: &str) -> Option<usize> {
        let width = usize::from(self.area.width);
        let margin = usize::from(width > 2);
        let esc = width > 14;
        let right = if esc { width - 4 } else { width };
        let aside_x = (!aside.is_empty() && esc && right >= aside.width() + 3 + margin + 8)
            .then(|| right - 3 - aside.width());
        if let Some(x) = aside_x {
            self.text(x, 0, aside, self.palette.quiet);
        }
        let end = aside_x.map_or(right.saturating_sub(1), |x| x.saturating_sub(2));
        self.text(
            margin,
            0,
            &clipped(title, end.saturating_sub(margin)),
            self.palette.accent,
        );
        if esc {
            self.text(width - 4, 0, "Esc", self.palette.quiet);
            self.hit(width - 5, 0, 5, Action::CloseDialog);
        }
        aside_x
    }

    /// One row of buttons. Only the focused button is filled; the default button,
    /// which Enter activates from a field, is bold accent text.
    fn buttons(
        &mut self,
        y: usize,
        labels: &[&str],
        focus: Option<usize>,
        default: Option<usize>,
        action: impl Fn(usize) -> Action,
    ) {
        let width = usize::from(self.area.width);
        let room = width.saturating_sub(1);
        let total: usize = labels.iter().map(|label| label.width() + 3).sum();
        let style = |index| {
            if focus == Some(index) {
                self.palette.selected
            } else if default == Some(index) {
                self.palette.field.patch(self.palette.accent)
            } else {
                self.palette.field
            }
        };
        let mut x = 1;
        if total > room && room < labels.len() * 5 {
            let index = focus.or(default).unwrap_or(0).min(labels.len() - 1);
            let style = style(index);
            let used = self.text(x, y, &clipped(labels[index], room), style);
            self.hit(x, y, used, action(index));
            return;
        }
        for (index, label) in labels.iter().enumerate() {
            let allowance = if total > room {
                room / labels.len()
            } else {
                label.width() + 3
            };
            let label = format!(" {} ", clipped(label, allowance.saturating_sub(3)));
            let style = style(index);
            let used = self.text(x, y, &label, style);
            self.hit(x, y, used, action(index));
            x += used + 1;
        }
    }

    /// The last row: an error, a neutral note, or a hint.
    fn hint(&mut self, y: usize, error: Option<&str>, note: Option<&str>, hint: &str) {
        let width = usize::from(self.area.width);
        let (text, style) = match (error, note) {
            (Some(error), _) => (format!("! {error}"), self.palette.warning),
            (None, Some(note)) => (note.to_owned(), self.palette.quiet),
            (None, None) => (hint.to_owned(), self.palette.quiet),
        };
        if !text.is_empty() {
            self.text(1, y, &clipped(&text, width.saturating_sub(2)), style);
        }
    }

    fn field(
        &mut self,
        index: usize,
        y: usize,
        x: usize,
        field: &Field,
        active: bool,
    ) -> Option<(u16, u16)> {
        let boxed = usize::from(self.area.width).saturating_sub(x + 1);
        if boxed == 0 {
            return None;
        }
        // The field box lines up with button chips; its text starts one cell in, like
        // their labels.
        let pad = usize::from(boxed > 4);
        fill(
            self.buffer,
            rect(
                usize::from(self.area.x) + x,
                usize::from(self.area.y) + y,
                boxed,
                1,
            ),
            self.palette.field,
        );
        let (x, width) = (x + pad, boxed - pad);
        let abs_x = usize::from(self.area.x) + x;
        let abs_y = usize::from(self.area.y) + y;
        let mut first = field.cursor;
        let mut left = 0;
        for (offset, g) in field.text[..field.cursor].grapheme_indices(true).rev() {
            let cells = g.width();
            if left + cells >= width {
                break;
            }
            left += cells;
            first = offset;
        }
        let style = if active && field.all {
            self.palette.field.patch(self.palette.selected)
        } else {
            self.palette.field
        };
        fill(self.buffer, rect(abs_x, abs_y, width, 1), style);
        let mut column = 0;
        for (offset, g) in field.text[first..].grapheme_indices(true) {
            let cells = g.width().max(1);
            if column + cells > width {
                break;
            }
            let text = if g.width() == 0 { "◌" } else { g };
            put(self.buffer, abs_x + column, abs_y, cells, text, style);
            self.hit(x + column, y, cells, Action::Field(index, first + offset));
            column += cells;
        }
        self.hit(
            x + column,
            y,
            width - column,
            Action::Field(index, field.text.len()),
        );
        (active && !field.all).then(|| ((abs_x + left) as u16, abs_y as u16))
    }

    fn prompt(&mut self, prompt: &Prompt) -> Option<(u16, u16)> {
        let height = usize::from(self.area.height);
        let fields = prompt.kind.fields();
        let count = fields.len();
        let width = usize::from(self.area.width);
        let button_focus = prompt.focus.checked_sub(count);
        let default = button_focus
            .is_none()
            .then_some(prompt.kind.default_button());
        if height == 1 {
            if prompt.focus < count {
                return self.field(prompt.focus, 0, 0, &prompt.fields[prompt.focus], true);
            }
            self.buttons(0, prompt.kind.buttons(), button_focus, None, Action::Submit);
            return None;
        }
        self.title_aside(prompt.kind.title(), prompt.count.as_deref().unwrap_or(""));
        let can_show_fields = height > count;
        // A single field is described by the title, so only Replace shows labels.
        let field_x = if count > 1 && width > 24 {
            fields.iter().map(|label| label.width()).max().unwrap_or(0) + 3
        } else {
            1
        };
        let mut cursor = None;
        for (index, label) in fields.iter().enumerate() {
            if !can_show_fields && index != prompt.focus {
                continue;
            }
            if !can_show_fields && button_focus.is_some() {
                break;
            }
            let y = if can_show_fields { index + 1 } else { 1 };
            if field_x > 1 {
                self.text(1, y, label, self.palette.quiet);
            }
            cursor = cursor.or(self.field(
                index,
                y,
                field_x,
                &prompt.fields[index],
                index == prompt.focus,
            ));
        }
        if height > count + 1 || button_focus.is_some() {
            self.buttons(
                (count + 1).min(height - 1),
                prompt.kind.buttons(),
                button_focus,
                default,
                Action::Submit,
            );
        }
        if height > count + 2 {
            self.hint(
                count + 2,
                prompt.error.as_deref(),
                prompt.note.as_deref(),
                prompt.kind.hint(),
            );
        } else if let Some(error) = prompt.error.as_deref().filter(|_| height > 2) {
            if button_focus.is_none() {
                let y = (count + 2).min(height - 1);
                fill(
                    self.buffer,
                    rect(self.area.x.into(), usize::from(self.area.y) + y, width, 1),
                    self.palette.panel,
                );
                self.hint(y, Some(error), None, "");
            }
        }
        cursor
    }

    fn path_prompt(&mut self, prompt: &mut Prompt) -> Option<(u16, u16)> {
        let height = usize::from(self.area.height);
        if height < 3 {
            return self.prompt(prompt);
        }
        let width = usize::from(self.area.width);
        let button_focused = prompt.focus > 0;
        let reserved = if height >= 5 {
            4
        } else {
            2 + usize::from(button_focused)
        };
        let completion = prompt.completion.as_mut().expect("path prompt");
        let visible = completion.visible_choices(height.saturating_sub(reserved));

        self.title(prompt.kind.title());
        let field_x = 1;
        let cursor = self.field(0, 1, field_x, &prompt.fields[0], !button_focused);
        let mut y = 2;
        for index in visible.clone() {
            let name = &completion.choices[index];
            let style = if !button_focused && completion.selected == Some(index) {
                self.palette.field.patch(self.palette.selected)
            } else if name.ends_with('/') {
                self.palette.field.patch(self.palette.accent)
            } else {
                self.palette.field
            };
            let room = width.saturating_sub(field_x + 1);
            fill(
                self.buffer,
                rect(
                    usize::from(self.area.x) + field_x,
                    usize::from(self.area.y) + y,
                    room,
                    1,
                ),
                style,
            );
            self.text(
                field_x + 1,
                y,
                &clipped(name, room.saturating_sub(2)),
                style,
            );
            self.hit(field_x, y, room, Action::CompletePath(index));
            y += 1;
        }
        if y < height {
            let focus = button_focused.then_some(0);
            self.buttons(y, prompt.kind.buttons(), focus, Some(0), Action::Submit);
            y += 1;
        }
        if y < height {
            let hint = match &prompt.error {
                Some(_) => "",
                None if !visible.is_empty() && completion.selected.is_some() && !button_focused => {
                    "↑↓ Navigate   Tab/Enter Complete"
                }
                None if !visible.is_empty() => "↑↓ Navigate   Tab Complete",
                None if prompt.fields[0].text.is_empty() => "Type / to browse from root",
                None => "Enter to submit the path",
            };
            let total = completion.choices.len();
            let count = if prompt.error.is_none() && !visible.is_empty() && visible.len() < total {
                format!("{}–{}/{total}", visible.start + 1, visible.end)
            } else {
                String::new()
            };
            if !count.is_empty() && count.width() + 4 < width {
                self.text(width - count.width() - 1, y, &count, self.palette.quiet);
            }
            let room = if count.is_empty() {
                width
            } else {
                width.saturating_sub(count.width() + 2)
            };
            let saved = self.area.width;
            self.area.width = room as u16;
            self.hint(y, prompt.error.as_deref(), None, hint);
            self.area.width = saved;
        }
        cursor
    }
}

/// Dialog widths: S for decisions, M for tool panels, L for reference dialogs.
const DIALOG_S: usize = 48;
const DIALOG_M: usize = 64;
const DIALOG_L: usize = 76;

#[derive(Clone, Copy)]
enum Place {
    /// Tool panels rest on the footer, so no document row shows beneath them.
    Docked,
    /// Decisions and reference dialogs centre in the document area.
    Centered,
}

/// Lays a dialog out between `top` (the first document row) and the footer. It moves
/// up over the header only when the document area is too short for it.
fn panel(area: Rect, top: usize, width: usize, height: usize, place: Place) -> Rect {
    let area_width = usize::from(area.width);
    let area_height = usize::from(area.height);
    let bottom = area_height - usize::from(area_height > 1);
    let w = if area_width >= width + 4 {
        width
    } else if area_width >= 44 {
        area_width - 4
    } else {
        area_width
    };
    let h = height.min(bottom.max(1));
    let top = top.min(bottom.saturating_sub(h));
    let x = (area_width - w) / 2;
    let y = match place {
        Place::Docked => bottom.saturating_sub(h),
        Place::Centered => top + (bottom.saturating_sub(top + h)) / 2,
    };
    rect(x, y, w, h)
}

fn toggle_state(
    action: Action,
    config: &crate::config::Config,
    hide_dotfiles: bool,
) -> Option<bool> {
    match action {
        Action::Numbers => Some(config.line_numbers),
        Action::Wrap => Some(config.word_wrap),
        Action::Mouse => Some(config.mouse),
        Action::Syntax => Some(config.syntax),
        Action::Minimap => Some(config.minimap),
        Action::HideDotfiles => Some(hide_dotfiles),
        _ => None,
    }
}

/// Content width: padding, an optional check column, the label, and the shortcut.
fn menu_width(
    entries: &[crate::app::MenuEntry],
    config: &crate::config::Config,
    hide_dotfiles: bool,
) -> usize {
    let checks = entries
        .iter()
        .any(|(_, _, action)| toggle_state(*action, config, hide_dotfiles).is_some());
    let label = entries
        .iter()
        .map(|(label, ..)| label.width())
        .max()
        .unwrap_or(0)
        + 2 * usize::from(checks);
    let key = entries
        .iter()
        .map(|(_, key, _)| key.width())
        .max()
        .unwrap_or(0);
    1 + label + if key > 0 { 4 + key } else { 0 } + 1
}

/// The pending confirmation's title, the files it concerns, and its buttons.
fn confirmation(app: &App, pending: Pending) -> (String, Option<String>, &'static [&'static str]) {
    let dirty: Vec<String> = app
        .tabs
        .values()
        .filter(|tab| tab.doc.dirty())
        .map(|tab| clean(&tab.name()).into_owned())
        .collect();
    match pending {
        Pending::QuitShells => (
            "End running shells and quit?".into(),
            None,
            &["End and quit", "Cancel"],
        ),
        Pending::EndShell(index) => (
            format!("End shell {}?", app.shells.sessions[index].number),
            None,
            &["End", "Cancel"],
        ),
        Pending::Close(index) => (
            format!("Save changes to {}?", clean(&app.tabs[&index].name())),
            None,
            &["Save", "Discard", "Cancel"],
        ),
        Pending::Quit if dirty.len() > 1 => (
            format!("Save changes in {} tabs?", dirty.len()),
            Some(dirty.join(", ")),
            &["Save all", "Discard all", "Cancel"],
        ),
        _ => (
            format!(
                "Save changes to {}?",
                dirty.first().map_or("this file", String::as_str)
            ),
            None,
            &["Save", "Discard", "Cancel"],
        ),
    }
}

fn buttons_width(labels: &[&str]) -> usize {
    labels.iter().map(|label| label.width() + 3).sum::<usize>() + 1
}

#[derive(Clone, Copy)]
enum HelpRow {
    Heading(&'static str),
    Entry(&'static str, &'static str),
    Gap,
}

type HelpGroup = (&'static str, &'static [(&'static str, &'static str)]);

fn help_rows(groups: &[HelpGroup]) -> Vec<HelpRow> {
    let mut rows = Vec::new();
    for (index, &(heading, entries)) in groups.iter().enumerate() {
        if index > 0 {
            rows.push(HelpRow::Gap);
        }
        rows.push(HelpRow::Heading(heading));
        rows.extend(
            entries
                .iter()
                .map(|&(key, meaning)| HelpRow::Entry(key, meaning)),
        );
    }
    rows
}

/// Key column and description widths for a set of groups.
fn help_widths(groups: &[HelpGroup]) -> (usize, usize) {
    let entries = || groups.iter().flat_map(|(_, entries)| entries.iter());
    let key = entries().map(|(key, _)| key.width()).max().unwrap_or(0);
    let meaning = entries()
        .map(|(_, meaning)| meaning.width())
        .max()
        .unwrap_or(0);
    (key, meaning)
}

/// Splits the groups into two columns of similar height.
fn help_split() -> usize {
    (1..HELP.len())
        .min_by_key(|&split| {
            help_rows(&HELP[..split])
                .len()
                .max(help_rows(&HELP[split..]).len())
        })
        .unwrap_or(1)
}

fn help_column_width(groups: &[HelpGroup]) -> usize {
    let (key, meaning) = help_widths(groups);
    key + 2 + meaning
}

/// Width and rows of the two-column layout.
fn help_two_columns() -> (usize, usize) {
    let split = help_split();
    let width = 1 + help_column_width(&HELP[..split]) + 3 + help_column_width(&HELP[split..]) + 1;
    let rows = help_rows(&HELP[..split])
        .len()
        .max(help_rows(&HELP[split..]).len());
    (width, rows)
}

fn draw_help(dialog: &mut Dialog<'_>, offset: &mut usize) {
    let width = usize::from(dialog.area.width);
    let height = usize::from(dialog.area.height);
    let palette = dialog.palette;
    let (two_width, _) = help_two_columns();
    let columns: Vec<(Vec<HelpRow>, usize, usize)> = if width >= two_width {
        let split = help_split();
        let left = help_column_width(&HELP[..split]);
        [(&HELP[..split], 1), (&HELP[split..], 1 + left + 3)]
            .into_iter()
            .map(|(groups, x)| (help_rows(groups), x, help_widths(groups).0 + 2))
            .collect()
    } else {
        let (key, meaning) = help_widths(HELP);
        let key_column = key + 2;
        // Each key sits above its description once the two no longer fit side by side.
        let stacked = width < 1 + key_column + meaning + 1;
        let mut rows = Vec::new();
        for row in help_rows(HELP) {
            match row {
                HelpRow::Entry(key, meaning) if stacked => {
                    rows.push(HelpRow::Entry(key, ""));
                    rows.push(HelpRow::Entry("", meaning));
                }
                row => rows.push(row),
            }
        }
        vec![(rows, 1, if stacked { 0 } else { key_column })]
    };
    let total = columns
        .iter()
        .map(|(rows, ..)| rows.len())
        .max()
        .unwrap_or(0);
    let mut visible = height.saturating_sub(1);
    if visible < total && height > 2 {
        visible -= 1;
    }
    *offset = (*offset).min(total.saturating_sub(visible.max(1)));
    dialog.title("Keyboard & mouse");
    for (rows, x, key_column) in &columns {
        for (row, item) in rows.iter().skip(*offset).take(visible).enumerate() {
            let y = row + 1;
            match *item {
                HelpRow::Heading(text) => {
                    dialog.text(*x, y, text, palette.quiet);
                }
                HelpRow::Entry(key, meaning) if *key_column == 0 => {
                    if meaning.is_empty() {
                        dialog.text(
                            x + 2,
                            y,
                            &clipped(key, width.saturating_sub(x + 3)),
                            palette.accent,
                        );
                    } else {
                        dialog.text(
                            x + 4,
                            y,
                            &clipped(meaning, width.saturating_sub(x + 5)),
                            Style::default(),
                        );
                    }
                }
                HelpRow::Entry(key, meaning) => {
                    dialog.text(*x, y, &clipped(key, key_column - 2), palette.accent);
                    let start = x + key_column;
                    dialog.text(
                        start,
                        y,
                        &clipped(meaning, width.saturating_sub(start + 1)),
                        Style::default(),
                    );
                }
                HelpRow::Gap => {}
            }
        }
    }
    if visible < total && height > 2 {
        let y = height - 1;
        dialog.text(1, y, "↑ Earlier   ↓ More", palette.quiet);
        dialog.hit(1, y, 9, Action::HelpUp);
        dialog.hit(12, y, 6, Action::HelpDown);
    }
}

/// Mutes everything outside a modal dialog so the dialog is clearly in front.
fn dim_backdrop(buffer: &mut Buffer, area: Rect, bounds: Rect, palette: &Palette) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if bounds.contains((x, y).into()) {
                continue;
            }
            let Some(cell) = buffer.cell_mut((x, y)) else {
                continue;
            };
            match (palette.colors, cell.fg, cell.bg) {
                (Colors::Mono | Colors::Basic, ..) => {
                    cell.modifier.insert(Modifier::DIM);
                }
                (Colors::True, Color::Rgb(r, g, b), Color::Rgb(br, bg, bb)) => {
                    let mix = |a: u8, b: u8| ((u16::from(a) + u16::from(b) * 2) / 3) as u8;
                    cell.fg = Color::Rgb(mix(r, br), mix(g, bg), mix(b, bb));
                }
                _ => cell.fg = palette.muted,
            }
            cell.modifier.remove(Modifier::BOLD);
        }
    }
}

fn draw_overlay(
    buffer: &mut Buffer,
    app: &mut App,
    palette: &Palette,
    area: Rect,
) -> Option<(u16, u16)> {
    // Without a fill, a quiet border separates dialogs from the document.
    let bordered = matches!(palette.colors, Colors::Mono | Colors::Basic);
    let edge = 2 * usize::from(bordered);
    let top = app.geo.top;
    let area_width = usize::from(area.width);
    // Scrollable dialogs stay inside the document area unless it is very short.
    let room = usize::from(area.height).saturating_sub(top + 1).max(10);
    let confirm = match app.overlay.as_ref()? {
        Overlay::Confirm { pending, .. } => Some(confirmation(app, *pending)),
        _ => None,
    };
    let menu_x = |action: Action, width: usize, hits: &[Hit]| {
        let title = hits
            .iter()
            .find(|hit| hit.action == action)
            .or_else(|| hits.iter().find(|hit| hit.action == Action::FileMenu))
            .map(|hit| hit.area);
        let x = title.map_or(area_width.saturating_sub(width), |title| {
            let (left, right) = (usize::from(title.x), usize::from(title.right()));
            if left + width <= area_width {
                left
            } else {
                right.saturating_sub(width)
            }
        });
        x.min(area_width.saturating_sub(width))
    };
    let entries = match app.overlay.as_ref() {
        Some(Overlay::Menu { kind, .. }) => kind.entries(app.workspace.split(), &app.shells),
        _ => Vec::new(),
    };
    let overlay = app.overlay.as_mut()?;
    let bounds = match overlay {
        Overlay::Prompt(prompt) => {
            let rows = match &prompt.completion {
                Some(completion) => 4 + completion.choices.len().min(PATH_SUGGESTION_ROWS),
                None => prompt.kind.fields().len() + 3,
            };
            panel(area, top, DIALOG_M + edge, rows + edge, Place::Docked)
        }
        Overlay::Appearance(_) => {
            let rows = if area.width < 68 { 19 } else { 12 };
            panel(
                area,
                top,
                DIALOG_L + edge,
                (rows + edge).min(room),
                Place::Centered,
            )
        }
        Overlay::Confirm { .. } => {
            let (_, names, labels) = confirm.as_ref().expect("confirmation");
            let width = panel(area, top, DIALOG_S + edge, 1, Place::Centered).width;
            let stacked = buttons_width(labels) + edge > usize::from(width);
            let rows = 1 + usize::from(names.is_some()) + if stacked { 3 } else { 2 };
            panel(area, top, DIALOG_S + edge, rows + edge, Place::Centered)
        }
        Overlay::Help { .. } => {
            let (two_width, two_rows) = help_two_columns();
            let (width, rows) = if area_width >= two_width + edge + 4 {
                (two_width, two_rows)
            } else {
                (DIALOG_L, help_rows(HELP).len())
            };
            panel(
                area,
                top,
                width + edge,
                (rows + 1 + edge).min(room),
                Place::Centered,
            )
        }
        Overlay::Menu { kind, .. } => {
            let width =
                (menu_width(&entries, &app.config, app.files.hide_dotfiles) + edge).min(area_width);
            let action = match kind {
                Menu::File => Action::FileMenu,
                Menu::Edit => Action::EditMenu,
                Menu::View => Action::ViewMenu,
                Menu::Files => Action::FilesMenu,
                Menu::Shells => Action::ShellMenu,
            };
            let x = menu_x(action, width, &app.hits);
            let visible = if *kind == Menu::View {
                entries.len().min(12)
            } else {
                entries.len()
            };
            let height = (visible + edge).min(usize::from(area.height));
            let y = match kind {
                Menu::Shells => usize::from(app.workspace.layout.terminal.y).saturating_sub(height),
                Menu::Files => usize::from(app.workspace.layout.files.y) + 1,
                _ => app.geo.header,
            }
            .min(usize::from(area.height.saturating_sub(1)));
            rect(x, y, width, height.min(usize::from(area.height) - y))
        }
    };
    app.overlay_area = Some(bounds);
    app.hits.retain(|hit| !bounds.intersects(hit.area));
    if matches!(
        overlay,
        Overlay::Confirm { .. } | Overlay::Help { .. } | Overlay::Appearance(_)
    ) {
        dim_backdrop(buffer, area, bounds, palette);
    }
    fill(buffer, bounds, palette.panel);
    let mut inner = bounds;
    if bordered && bounds.width >= 4 && bounds.height >= 3 {
        let frame = Block::bordered().border_style(palette.panel.patch(palette.quiet));
        inner = frame.inner(bounds);
        frame.render(bounds, buffer);
    }
    let mut dialog = Dialog {
        buffer,
        hits: &mut app.hits,
        area: inner,
        palette,
    };
    match overlay {
        Overlay::Prompt(prompt) if prompt.completion.is_some() => {
            return dialog.path_prompt(prompt)
        }
        Overlay::Prompt(prompt) => return dialog.prompt(prompt),
        Overlay::Appearance(editor) => appearance::draw(&mut dialog, editor),
        Overlay::Confirm { index, .. } => {
            let (title, names, labels) = confirm.expect("confirmation");
            let width = usize::from(inner.width);
            let height = usize::from(inner.height);
            if height > 1 {
                dialog.title(&title);
            }
            let mut y = usize::from(height > 1);
            if let Some(names) = names.filter(|_| height >= 4) {
                dialog.text(
                    1,
                    y,
                    &clipped(&names, width.saturating_sub(2)),
                    palette.quiet,
                );
                y += 1;
            }
            if buttons_width(labels) <= width {
                dialog.buttons(height - 1, labels, Some(*index), None, Action::Confirm);
            } else if height.saturating_sub(y) >= labels.len() {
                // Stacked rather than shortened: a destructive label stays whole.
                let rows = height - labels.len();
                for (row, label) in labels.iter().enumerate() {
                    let style = if row == *index {
                        palette.selected
                    } else {
                        palette.field
                    };
                    let used = dialog.text(1, rows + row, &format!(" {label} "), style);
                    dialog.hit(1, rows + row, used, Action::Confirm(row));
                }
            } else {
                let used = dialog.text(
                    1,
                    height - 1,
                    &format!(" {} ", labels[*index]),
                    palette.selected,
                );
                dialog.hit(1, height - 1, used, Action::Confirm(*index));
            }
        }
        Overlay::Menu { index, offset, .. } => {
            *index = (*index).min(entries.len().saturating_sub(1));
            let height = usize::from(inner.height).max(1);
            let width = usize::from(inner.width);
            if *index < *offset {
                *offset = *index;
            }
            if *index >= *offset + height {
                *offset = *index + 1 - height;
            }
            let checks = entries.iter().any(|(_, _, action)| {
                toggle_state(*action, &app.config, app.files.hide_dotfiles).is_some()
            });
            for (row, (label, &shortcut, &action)) in entries
                .iter()
                .map(|(label, shortcut, action)| (label.as_ref(), shortcut, action))
                .skip(*offset)
                .take(height)
                .enumerate()
            {
                let selected = *index == row + *offset;
                let style = if selected {
                    palette.selected
                } else {
                    Style::default()
                };
                if selected {
                    fill(
                        dialog.buffer,
                        rect(inner.x.into(), usize::from(inner.y) + row, width, 1),
                        palette.panel.patch(style),
                    );
                }
                let mut x = 1;
                if checks {
                    if toggle_state(action, &app.config, app.files.hide_dotfiles) == Some(true) {
                        dialog.text(x, row, "✓", if selected { style } else { palette.accent });
                    }
                    x += 2;
                }
                let key = if width >= x + label.width() + shortcut.width() + 3 {
                    shortcut
                } else {
                    ""
                };
                dialog.text(
                    x,
                    row,
                    &clipped(
                        label,
                        width.saturating_sub(x + if key.is_empty() { 1 } else { key.len() + 2 }),
                    ),
                    style,
                );
                if !key.is_empty() {
                    dialog.text(
                        width - key.len() - 1,
                        row,
                        key,
                        if selected { style } else { palette.quiet },
                    );
                }
                dialog.hit(0, row, width, action);
            }
            if *offset > 0 {
                dialog.text(width.saturating_sub(1), 0, "↑", palette.quiet);
            }
            if *offset + height < entries.len() {
                dialog.text(width.saturating_sub(1), height - 1, "↓", palette.quiet);
            }
        }
        Overlay::Help { offset } => draw_help(&mut dialog, offset),
    }
    None
}

fn panel_button(
    buffer: &mut Buffer,
    hits: &mut Vec<Hit>,
    area: Rect,
    x: usize,
    label: &str,
    action: Action,
    style: Style,
) -> usize {
    let room = usize::from(area.right()).saturating_sub(x);
    if room < label.width() {
        return 0;
    }
    let used = put(buffer, x, area.y.into(), room, label, style);
    hit(hits, x, area.y.into(), used, action);
    used
}

fn draw_panel_scrollbar(buffer: &mut Buffer, app: &App, palette: &Palette, panel: Panel) {
    let area = app.workspace.layout.scrollbar(panel);
    fill(buffer, area, palette.bar);
    let Some((track, bar)) = app.panel_scrollbar(panel) else {
        return;
    };
    for row in track.top()..track.bottom() {
        let thumb = bar.contains(usize::from(row - track.y));
        let ink = if thumb && app.dragging_panel_scrollbar(panel) {
            palette.accent
        } else {
            palette.quiet
        };
        put(
            buffer,
            track.x.into(),
            row.into(),
            1,
            if thumb { "█" } else { "│" },
            palette.bar.patch(ink),
        );
    }
}

fn draw_files(buffer: &mut Buffer, app: &mut App, palette: &Palette) {
    use crate::files::RowKind;
    let area = app.workspace.layout.files;
    if area.is_empty() {
        return;
    }
    fill(buffer, area, palette.panel);
    let style = palette.bar.patch(palette.accent);
    let (x, y, width) = (
        usize::from(area.x),
        usize::from(area.y),
        usize::from(area.width),
    );
    fill(buffer, rect(x, y, width, 1), palette.bar);
    let title = if app.workspace.focus == Focus::Files {
        "▸Files"
    } else {
        " Files"
    };
    put(buffer, x, y, width, title, style);
    if width >= 11 {
        panel_button(
            buffer,
            &mut app.hits,
            area,
            x + width - 5,
            " Hide",
            Action::Files,
            style,
        );
    }
    if width >= 19 {
        panel_button(
            buffer,
            &mut app.hits,
            area,
            x + 7,
            "Folder…",
            Action::Folder,
            style,
        );
    }
    if width >= 22 {
        panel_button(
            buffer,
            &mut app.hits,
            area,
            x + width - 8,
            " … ",
            Action::FilesMenu,
            style,
        );
    }
    let body = app.workspace.layout.panel_content(Panel::Files);
    let width = usize::from(body.width);
    let rows = usize::from(body.height);
    app.files.scroll(0, rows);
    let active = app
        .tab()
        .location
        .as_ref()
        .map(|location| location.display.clone());
    for (index, row) in app
        .files
        .rows
        .iter()
        .enumerate()
        .skip(app.files.offset)
        .take(rows)
    {
        let y = y + 1 + index - app.files.offset;
        let style = if index == app.files.selected {
            palette.panel.patch(palette.selected)
        } else {
            palette.panel
        };
        fill(buffer, rect(x, y, width, 1), style);
        let marker = if active.as_ref().is_some_and(|path| *path == row.path) {
            "•"
        } else {
            " "
        };
        put(buffer, x, y, width, marker, style.patch(palette.accent));
        let indent = (2 * row.depth).min(width.saturating_sub(5));
        let icon = match row.kind {
            RowKind::Folder(true) => "▾ ",
            RowKind::Folder(false) => "▸ ",
            RowKind::Link => "↗ ",
            RowKind::File | RowKind::Message => "  ",
        };
        let label = format!("{icon}{}", clean(&row.label));
        let pad = (1 + indent).min(width);
        put(
            buffer,
            x + pad,
            y,
            width - pad,
            &clipped(&label, width - pad),
            style,
        );
        hit(&mut app.hits, x, y, width, Action::FileRow(index));
    }
    draw_panel_scrollbar(buffer, app, palette, Panel::Files);
}

fn shell_color(palette: &Palette, value: vt100::Color, default: Color) -> Color {
    match (palette.colors, value) {
        (Colors::Mono, _) | (_, vt100::Color::Default) => default,
        (_, vt100::Color::Idx(index)) => {
            const BASIC: [Color; 16] = [
                Color::Black,
                Color::Red,
                Color::Green,
                Color::Yellow,
                Color::Blue,
                Color::Magenta,
                Color::Cyan,
                Color::Gray,
                Color::DarkGray,
                Color::LightRed,
                Color::LightGreen,
                Color::LightYellow,
                Color::LightBlue,
                Color::LightMagenta,
                Color::LightCyan,
                Color::White,
            ];
            BASIC
                .get(usize::from(index))
                .copied()
                .unwrap_or_else(|| palette.colors.syntax(Color::Indexed(index)))
        }
        (_, vt100::Color::Rgb(r, g, b)) => palette.colors.syntax(Color::Rgb(r, g, b)),
    }
}

fn draw_terminal(buffer: &mut Buffer, app: &mut App, palette: &Palette) -> Option<(u16, u16)> {
    let area = app.workspace.layout.terminal;
    if area.is_empty() {
        return None;
    }
    fill(
        buffer,
        rect(area.x.into(), area.y.into(), area.width.into(), 1),
        palette.bar,
    );
    let (x, y, width) = (
        usize::from(area.x),
        usize::from(area.y),
        usize::from(area.width),
    );
    let focused = app.workspace.focus == Focus::Shell;
    let docked = !app.workspace.layout.grip(Divider::Terminal).is_empty();
    let title = match (focused, docked) {
        (true, true) => "▸Terminal↕",
        (false, true) => " Terminal↕",
        (true, false) => "▸Terminal ",
        (false, false) => " Terminal ",
    };
    let style = palette.bar.patch(palette.accent);
    let mut next = x + put(buffer, x, y, width, title, style);
    let limit = if width >= 16 {
        let end = x + width - 6;
        panel_button(
            buffer,
            &mut app.hits,
            area,
            end,
            " Hide ",
            Action::Terminal,
            style,
        );
        end
    } else {
        x + width
    };
    let shell = app.shells.sessions.get(app.shells.selected);
    let label = shell.map(|shell| match shell.status {
        Some(status) => status.code().map_or_else(
            || format!(" Shell {} · ended ", shell.number),
            |code| format!(" Shell {} · exit {code} ", shell.number),
        ),
        None => format!(" Shell {} ", shell.number),
    });
    let far = [
        (" New ", Action::ShellNew),
        (" End ", Action::ShellEnd),
        (" Copy ", Action::ShellCopy),
        (" Paste ", Action::ShellPaste),
    ];
    if let Some(label) = label {
        let label = format!("{label}› ");
        if next + label.width() + 5 <= limit {
            next += panel_button(
                buffer,
                &mut app.hits,
                area,
                next,
                &label,
                Action::ShellMenu,
                style,
            );
        }
    }
    for (label, action) in far {
        if next + label.width() <= limit && (shell.is_some() || action == Action::ShellNew) {
            next += panel_button(buffer, &mut app.hits, area, next, label, action, style);
        }
    }
    draw_panel_scrollbar(buffer, app, palette, Panel::Terminal);
    let shell = shell?;
    let screen = shell.screen();
    let body = app.workspace.layout.panel_content(Panel::Terminal);
    for row in 0..body.height {
        for col in 0..body.width {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            let mut style = palette.base;
            if let Some(default) = style.fg {
                style = style.fg(shell_color(palette, cell.fgcolor(), default));
            }
            if let Some(default) = style.bg {
                style = style.bg(shell_color(palette, cell.bgcolor(), default));
            }
            for (enabled, modifier) in [
                (cell.bold(), Modifier::BOLD),
                (cell.italic(), Modifier::ITALIC),
                (cell.underline(), Modifier::UNDERLINED),
                (cell.inverse(), Modifier::REVERSED),
            ] {
                if enabled {
                    style = style.add_modifier(modifier);
                }
            }
            if shell.selection.is_some_and(|(start, end)| {
                start != end && (start.min(end)..=start.max(end)).contains(&(row, col))
            }) {
                style = style.patch(palette.selected);
            }
            if let Some(target) = buffer.cell_mut((body.x + col, body.y + row)) {
                let content = cell.contents();
                target.set_style(style);
                if !cell.is_wide_continuation() && !content.is_empty() {
                    let allowed = if cell.is_wide() { 2 } else { 1 };
                    if content.width() <= allowed
                        && content.width() <= usize::from(body.width - col)
                    {
                        target.set_symbol(&clean(content));
                    } else {
                        target.set_symbol("�");
                    }
                }
            }
        }
    }
    let (row, col) = screen.cursor_position();
    (focused
        && shell.running()
        && !screen.hide_cursor()
        && screen.scrollback() == 0
        && col < body.width
        && row < body.height)
        .then_some((body.x + col, body.y + row))
}

pub fn render(frame: &mut Frame<'_>, app: &mut App) {
    let area = frame.area();
    if area.is_empty() {
        return;
    }
    app.prepare(area.width, area.height);
    app.hits.clear();
    app.overlay_area = None;
    let palette = Palette::new(app.config.theme, app.config.accent);
    let buffer = frame.buffer_mut();
    fill(buffer, area, palette.base);
    draw_header(buffer, app, &palette);
    let mut cursor = None;
    for (group, area) in app.workspace.layout.editors.into_iter().enumerate() {
        if area.is_empty() {
            continue;
        }
        let id = app.workspace.groups[group].selected;
        if app.tabs[&id].geo.top > usize::from(area.y) && area.width >= 7 {
            draw_tabs(buffer, app, &palette, group, area);
        }
        let caret = draw_document(buffer, app, &palette, id, area.x.into());
        if id == app.active && app.workspace.focus == Focus::Editor {
            cursor = caret;
        }
    }
    for divider in Divider::ALL {
        let area = app.workspace.layout.divider(divider);
        let style = if app.resizing_divider(divider) {
            palette.bar.patch(palette.accent)
        } else {
            palette.bar.patch(palette.quiet)
        };
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                let marker = match divider {
                    Divider::Terminal if x == area.x + area.width / 2 => "↕",
                    Divider::Terminal => "─",
                    Divider::Files if y == area.y => "↔",
                    _ => "│",
                };
                put(buffer, x.into(), y.into(), 1, marker, style);
            }
        }
    }
    if let Some(drag) = app.tab_drag.and_then(|drag| drag.target) {
        let area = drag.marker;
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                if let Some(cell) = buffer.cell_mut((x, y)) {
                    cell.set_style(palette.selected);
                }
            }
        }
    }
    draw_files(buffer, app, &palette);
    cursor = draw_terminal(buffer, app, &palette).or(cursor);
    if area.height > 1 {
        draw_footer(buffer, app, &palette);
    }
    let cursor = if app.overlay.is_some() {
        draw_overlay(buffer, app, &palette, area)
    } else {
        cursor
    };
    if let Some(point) = cursor {
        frame.set_cursor_position(point);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn mascot_fits_above_the_document_and_tabs_at_the_header_breakpoint() {
        for (width, height, header) in [(48, 24, 1), (55, 23, 1), (55, 24, 3), (84, 30, 3)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut app = crate::app::tests::app(Vec::new());
            app.config.theme = Theme::Mono;
            terminal.draw(|frame| render(frame, &mut app)).unwrap();
            let buffer = terminal.backend().buffer();
            let sprite_x = BRAND_LABEL.len() as u16;
            let title_row = (header / 2) as u16;
            assert_eq!(app.geo.top, header);
            let title: String = (0..width)
                .map(|x| buffer[(x, title_row)].symbol())
                .collect();
            assert!(title.starts_with(" Ferlie "), "{title:?}");
            assert!(title.contains("Untitled"), "{title:?}");
            let filename_x = (0..width)
                .find(|&x| buffer[(x, title_row)].symbol() == "U")
                .unwrap();
            for x in filename_x - 1..=filename_x + 8 {
                assert!(buffer[(x, title_row)].modifier.contains(Modifier::REVERSED));
            }
            if header == 3 {
                let sprite_end = sprite_x + MASCOT_PIXELS[0].len() as u16;
                let mascot_row = |row| {
                    (sprite_x..sprite_end)
                        .map(|column| buffer[(column, row)].symbol())
                        .collect::<String>()
                };
                assert_eq!(mascot_row(0), "   ▄    ");
                assert_eq!(mascot_row(title_row), " ▄█▀█▀▄ ");
                assert_eq!(mascot_row(2), "  ▀▀▀▀  ");
                assert!(filename_x > sprite_end);
            }
            if width == 84 {
                // The title is left-aligned after the mascot rather than centred.
                assert_eq!(filename_x, 18);
                app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
                terminal.draw(|frame| render(frame, &mut app)).unwrap();
                let dirty = &terminal.backend().buffer()[(27, title_row)];
                assert_eq!(dirty.symbol(), "●");
                assert!(dirty.modifier.contains(Modifier::REVERSED));
            }

            let file_menu = app
                .hits
                .iter()
                .find(|hit| hit.action == Action::FileMenu)
                .unwrap()
                .area;
            assert_eq!(file_menu.y, title_row);
            app.mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: file_menu.x + 1,
                row: title_row,
                modifiers: KeyModifiers::NONE,
            });
            terminal.draw(|frame| render(frame, &mut app)).unwrap();
            assert_eq!(app.overlay_area.unwrap().y as usize, header);
            app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

            app.act(Action::New);
            terminal.draw(|frame| render(frame, &mut app)).unwrap();
            assert_eq!(app.geo.top, header + 1);
            assert!(app.hits.iter().any(|hit| {
                matches!(hit.action, Action::Tab(_)) && hit.area.y as usize == header
            }));
        }
    }

    #[test]
    fn filename_fits_at_the_mascot_breakpoint() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("service.toml");
        let mut app = crate::app::tests::app(vec![path]);
        app.config.theme = Theme::Mono;
        let mut terminal = Terminal::new(TestBackend::new(55, 24)).unwrap();
        terminal.draw(|frame| render(frame, &mut app)).unwrap();
        let buffer = terminal.backend().buffer();
        let title: String = (0..55).map(|x| buffer[(x, 1)].symbol()).collect();
        assert!(title.contains("service.toml × File "), "{title:?}");
    }

    #[test]
    fn tab_close_controls_fit_the_visible_tabs() {
        let directory = tempfile::tempdir().unwrap();
        let paths = ["this-is-a-long-name.txt", "界界界界.txt", "last.txt"]
            .map(|name| directory.path().join(name));
        let mut app = crate::app::tests::app(paths.into());
        app.act(Action::Tab(1));
        for (width, height) in [(80, 18), (18, 5), (7, 5), (30, 4)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| render(frame, &mut app)).unwrap();
            let visible: Vec<_> = app
                .hits
                .iter()
                .filter_map(|hit| match hit.action {
                    Action::Tab(index) => Some((index, hit.area)),
                    _ => None,
                })
                .collect();
            let closes: Vec<_> = app
                .hits
                .iter()
                .filter_map(|hit| match hit.action {
                    Action::CloseTabAt(index) => Some((index, hit.area)),
                    _ => None,
                })
                .collect();
            assert_eq!(closes.len(), visible.len().max(1), "{width}×{height}");
            assert!(closes.iter().any(|&(index, _)| index == app.active));
            for (index, area) in closes {
                assert!(area.right() <= width);
                assert!((area.left()..area.right())
                    .any(|x| terminal.backend().buffer()[(x, area.y)].symbol() == "×"));
                if let Some((_, label)) = visible.iter().find(|&&(tab, _)| tab == index) {
                    assert!(!area.intersects(*label));
                }
            }
        }
    }

    #[test]
    fn dirty_markers_keep_mouse_targets_in_place() {
        let directory = tempfile::tempdir().unwrap();
        let paths =
            ["service.toml", "second.txt", "third.txt"].map(|name| directory.path().join(name));
        for (width, height, count) in [(55, 24, 1), (80, 18, 3), (18, 5, 3)] {
            let mut app = crate::app::tests::app(paths[..count].to_vec());
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let controls = |app: &App| {
                app.hits
                    .iter()
                    .filter(|hit| {
                        matches!(
                            hit.action,
                            Action::Tab(_) | Action::CloseTabAt(_) | Action::GroupTab(..)
                        )
                    })
                    .map(|hit| (hit.action, hit.area))
                    .collect::<Vec<_>>()
            };
            terminal.draw(|frame| render(frame, &mut app)).unwrap();
            let before = controls(&app);
            if width == 18 {
                assert!(before
                    .iter()
                    .any(|(action, _)| matches!(action, Action::GroupTab(..))));
            }
            app.paste_event("x");
            terminal.draw(|frame| render(frame, &mut app)).unwrap();
            assert!(before == controls(&app), "{width}×{height}");
        }
    }

    #[test]
    fn menus_without_shortcuts_keep_their_labels_whole() {
        let mut app = crate::app::tests::app(Vec::new());
        app.act(Action::ShellNew);
        app.act(Action::ShellMenu);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| render(frame, &mut app)).unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(screen.contains("✓ Shell 1"), "shell label was clipped");
        assert!(screen.contains("New shell"), "menu label was clipped");
    }

    #[test]
    fn saving_a_background_tab_on_close_keeps_the_active_tab() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("original.txt");
        let draft = directory.path().join("draft.txt");
        std::fs::write(&original, "original").unwrap();
        let mut app = crate::app::tests::app(Vec::new());
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        app.paste_event("draft content");
        app.act(Action::Open);
        app.paste_event(original.to_str().unwrap());
        app.key(key(KeyCode::Enter));
        let mut terminal = Terminal::new(TestBackend::new(80, 18)).unwrap();
        for first_click in [true, false] {
            terminal.draw(|frame| render(frame, &mut app)).unwrap();
            let area = app
                .hits
                .iter()
                .find(|hit| hit.action == Action::CloseTabAt(0))
                .unwrap()
                .area;
            app.mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: area.x + 1,
                row: area.y,
                modifiers: KeyModifiers::NONE,
            });
            app.mouse(MouseEvent {
                kind: MouseEventKind::Up(MouseButton::Left),
                column: area.x + 1,
                row: area.y,
                modifiers: KeyModifiers::NONE,
            });
            assert!(matches!(
                app.overlay,
                Some(Overlay::Confirm {
                    pending: Pending::Close(0),
                    ..
                })
            ));
            assert_eq!(app.active, 1);
            if first_click {
                app.key(key(KeyCode::Esc));
                assert_eq!(app.tabs.len(), 2);
            }
        }
        app.key(key(KeyCode::Enter));
        app.paste_event(draft.to_str().unwrap());
        app.key(key(KeyCode::Enter));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tab().name(), "original.txt");
        assert_eq!(std::fs::read_to_string(original).unwrap(), "original");
        assert_eq!(std::fs::read_to_string(draft).unwrap(), "draft content");
    }

    #[test]
    fn small_sizes_render_each_overlay() {
        for (width, height) in [(1, 1), (2, 2), (7, 3), (18, 5), (42, 12)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut app = crate::app::tests::app(Vec::new());
            app.act(Action::New);
            for action in [
                Action::Help,
                Action::EditMenu,
                Action::Appearance,
                Action::Open,
                Action::Replace,
                Action::Goto,
            ] {
                app.act(action);
                terminal.draw(|frame| render(frame, &mut app)).unwrap();
                app.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            }
        }
    }

    #[test]
    fn appearance_keeps_every_focused_control_visible_after_resize() {
        use crate::appearance::{Setting, FOCUS_COUNT};

        let mut app = crate::app::tests::app(Vec::new());
        app.act(Action::Appearance);
        for (width, height) in [(80, 18), (53, 20), (42, 12), (18, 5), (1, 1)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            for _ in 0..FOCUS_COUNT {
                terminal.draw(|frame| render(frame, &mut app)).unwrap();
                let Some(Overlay::Appearance(editor)) = &app.overlay else {
                    panic!("appearance must stay open");
                };
                let expected = if editor.focus < Setting::ALL.len() {
                    Action::AppearanceChange(editor.focus, true)
                } else {
                    Action::AppearanceFinish(editor.focus - Setting::ALL.len())
                };
                assert!(
                    app.hits.iter().any(|hit| hit.action == expected),
                    "{width}×{height}, focus {}",
                    editor.focus
                );
                app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
            }
        }
    }

    #[test]
    fn every_palette_keeps_its_signals_apart() {
        // CIE76 color difference: about 2.3 is just noticeable, 30 is clearly distinct.
        let lab = |color: Option<Color>| {
            let Some(Color::Rgb(r, g, b)) = color else {
                panic!("expected an RGB color, got {color:?}");
            };
            let linear = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            let (r, g, b) = (linear(r), linear(g), linear(b));
            let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
            let f = |t: f64| {
                if t > 0.008856 {
                    t.cbrt()
                } else {
                    7.787 * t + 16.0 / 116.0
                }
            };
            [
                116.0 * f(y) - 16.0,
                500.0 * (f(x) - f(y)),
                200.0 * (f(y) - f(z)),
            ]
        };
        let distance = |a: Option<Color>, b: Option<Color>| {
            let (a, b) = (lab(a), lab(b));
            (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
        };
        for theme in [Theme::Dark, Theme::Light] {
            for accent in [
                Accent::Teal,
                Accent::Blue,
                Accent::Violet,
                Accent::Amber,
                Accent::Rose,
            ] {
                let palette = Palette::with_colors(theme, accent, Colors::True);
                let case = format!("{theme:?} {accent:?}");
                assert!(
                    distance(palette.accent.fg, palette.warning.fg) > 30.0,
                    "{case}"
                );
                assert!(
                    distance(palette.modified.fg, palette.warning.fg) > 30.0,
                    "{case}"
                );
                assert!(
                    distance(palette.current_match.bg, palette.matched.bg) > 30.0,
                    "{case}"
                );
                assert!(
                    distance(palette.current_match.bg, palette.selected.bg) > 30.0,
                    "{case}"
                );
            }
        }
    }

    #[test]
    fn dialogs_stay_below_the_header() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.txt");
        std::fs::write(&path, "one\ntwo\n").unwrap();
        for (width, height) in [(80, 24), (120, 40), (60, 20)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut app = crate::app::tests::app(vec![path.clone()]);
            app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
            for action in [
                Action::Help,
                Action::Appearance,
                Action::Find,
                Action::Replace,
                Action::Goto,
                Action::Open,
                Action::Quit,
            ] {
                app.act(action);
                terminal.draw(|frame| render(frame, &mut app)).unwrap();
                let area = app.overlay_area.unwrap();
                assert!(
                    usize::from(area.y) >= app.geo.top,
                    "{width}×{height}: dialog at row {} covers the header",
                    area.y
                );
                assert!(usize::from(area.bottom()) < usize::from(height));
                app.act(Action::CloseDialog);
            }
        }
    }

    #[test]
    fn status_color_follows_its_tone_not_its_length() {
        let palette = Palette::new(Theme::Dark, Accent::Teal);
        for width in [80, 34] {
            let mut terminal = Terminal::new(TestBackend::new(width, 12)).unwrap();
            let mut app = crate::app::tests::app(Vec::new());
            for (status, ink) in [
                (
                    Status::warning("Read-only file · use File → Save as to edit a copy"),
                    palette.warning,
                ),
                (Status::success("Copied · Editor clipboard"), palette.accent),
            ] {
                app.status = Some(status);
                terminal.draw(|frame| render(frame, &mut app)).unwrap();
                let cell = &terminal.backend().buffer()[(3, 11)];
                assert_eq!(cell.fg, palette.bar.patch(ink).fg.unwrap(), "{width}");
            }
        }
    }
}
