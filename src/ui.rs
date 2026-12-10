mod appearance;

const PATH_SUGGESTION_ROWS: usize = 6;

use crate::{
    app::{Action, App, Field, Hit, Menu, Overlay, Pending, Prompt, NUMBERED_TAB_KEYS},
    config::{Accent, Theme},
    layout::{Geometry, Minimap, MASCOT_HEADER_ROWS},
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    Frame,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const BRAND_LABEL: &str = " Ferlie ";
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

    fn syntax(self, value: Color, light: bool) -> Color {
        if let Color::Rgb(r, g, b) = value {
            let basic = if r > g.saturating_add(35) && b > g {
                if light {
                    Color::Magenta
                } else {
                    Color::LightMagenta
                }
            } else if r > g.saturating_add(25) {
                if light {
                    Color::Red
                } else {
                    Color::LightRed
                }
            } else if b > r.saturating_add(20) {
                if light {
                    Color::Blue
                } else {
                    Color::LightBlue
                }
            } else if g > r.saturating_add(12) {
                if light {
                    Color::Green
                } else {
                    Color::LightGreen
                }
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
    current: Style,
    accent: Style,
    panel: Style,
    field: Style,
    selected: Style,
    matched: Style,
    bracket: Style,
    warning: Style,
    colors: Colors,
    light: bool,
}

impl Palette {
    fn new(theme: Theme, accent: Accent) -> Self {
        let theme = theme.effective();
        let colors = Colors::detect(theme);
        let light = theme == Theme::Light;
        let c = |d, l, basic| colors.color(if light { l } else { d }, basic);
        let fg = c((220, 227, 236), (28, 38, 48), Color::Reset);
        let bg = c((17, 22, 30), (248, 249, 246), Color::Reset);
        let bar = c((29, 37, 49), (227, 234, 232), Color::Reset);
        let panel = c((40, 50, 64), (218, 228, 225), Color::Reset);
        let current = c((23, 31, 42), (235, 241, 238), Color::Reset);
        let quiet = c((143, 160, 181), (75, 96, 108), Color::Reset);
        let (dark_ink, light_ink, dark_basic, light_basic, dark_selection, light_selection) =
            match accent {
                Accent::Teal => (
                    (116, 224, 199),
                    (14, 89, 73),
                    Color::Cyan,
                    Color::Blue,
                    (38, 99, 97),
                    (25, 100, 87),
                ),
                Accent::Blue => (
                    (145, 196, 255),
                    (31, 77, 149),
                    Color::LightBlue,
                    Color::Blue,
                    (41, 79, 131),
                    (41, 88, 152),
                ),
                Accent::Violet => (
                    (210, 178, 255),
                    (94, 53, 147),
                    Color::LightMagenta,
                    Color::Magenta,
                    (85, 60, 127),
                    (101, 69, 149),
                ),
                Accent::Amber => (
                    (255, 202, 114),
                    (116, 65, 14),
                    Color::LightYellow,
                    Color::Yellow,
                    (104, 74, 34),
                    (132, 79, 32),
                ),
                Accent::Rose => (
                    (255, 168, 192),
                    (139, 43, 76),
                    Color::LightRed,
                    Color::Red,
                    (115, 59, 83),
                    (145, 59, 92),
                ),
            };
        let accent = c(
            dark_ink,
            light_ink,
            if light { light_basic } else { dark_basic },
        );
        let brand_mark = c((47, 174, 176), (13, 108, 119), Color::Cyan);
        let brand_highlight = c((132, 238, 222), (37, 151, 143), Color::LightCyan);
        let warning = c(
            (255, 195, 122),
            (132, 61, 19),
            if light { Color::Red } else { Color::Yellow },
        );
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
            current: match colors {
                Colors::Mono | Colors::Basic => base.add_modifier(Modifier::BOLD),
                _ => base.bg(current),
            },
            accent: Style::default().fg(accent).add_modifier(Modifier::BOLD),
            panel: base.bg(panel),
            field: base,
            selected,
            matched,
            bracket: Style::default()
                .fg(accent)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            warning: Style::default().fg(warning).add_modifier(Modifier::BOLD),
            colors,
            light,
        }
    }
}

const HELP: &[(&str, &str)] = &[
    ("Click / drag", "Place the caret / select"),
    ("Scrollbar", "Click to jump or drag to scroll"),
    (
        "View → Minimap",
        "Toggle the file overview and click it to jump",
    ),
    ("Double / triple click", "Select a word / line"),
    ("Shift+Arrow", "Extend selection"),
    ("Ctrl+Left / Right", "Move by word"),
    ("Home / End", "Start / end of line"),
    ("Ctrl+Home / End", "Start / end of file"),
    ("Page Up / Down", "Move by a screen"),
    ("Ctrl+O", "Open a file in a tab"),
    ("Ctrl+S", "Save · File menu has Save as"),
    ("Ctrl+Q", "Quit"),
    ("Ctrl+A", "Select all"),
    ("Ctrl+C / X / V", "Copy / cut / paste"),
    ("Ctrl+Z / Y", "Undo / redo"),
    ("Ctrl+F", "Find · Enter / Shift+Enter"),
    ("Ctrl+H or F4", "Find and replace · Tab to actions"),
    ("Ctrl+G", "Go to line or line:column"),
    ("Ctrl+Page Up / Down", "Switch tabs"),
    (NUMBERED_TAB_KEYS, "Jump to tabs 1–9 or 10"),
    ("F2", "Toggle mouse for terminal selection"),
    ("F6", "Customize appearance"),
    ("F10", "Menus · Left / Right to switch"),
    ("F1 / Esc", "Help / close dialog"),
    ("Terminal Paste", "Paste from the local system over SSH"),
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

fn draw_header(buffer: &mut Buffer, app: &mut App, palette: &Palette) {
    let width = app.geo.width;
    let header = app.geo.header;
    let title_row = header / 2;
    fill(buffer, rect(0, 0, width, header), palette.bar);
    let mut limit = width;
    let menus = [
        (" Help ", Action::Help),
        (" View ", Action::ViewMenu),
        (" Edit ", Action::EditMenu),
        (" File ", Action::FileMenu),
    ];
    for (label, action) in menus {
        if limit < label.len() + 8 {
            break;
        }
        limit -= label.len();
        put(buffer, limit, title_row, label.len(), label, palette.bar);
        hit(&mut app.hits, limit, title_row, label.len(), action);
    }
    let start = if limit >= 24 {
        let brand_width = put(
            buffer,
            0,
            title_row,
            limit,
            BRAND_LABEL,
            palette.bar.patch(palette.accent),
        );
        if header == MASCOT_HEADER_ROWS {
            draw_mascot(buffer, brand_width, 0, palette);
            brand_width + MASCOT_PIXELS[0].len() + 1
        } else {
            brand_width + 1
        }
    } else {
        usize::from(limit > 4)
    };
    let tab = app.tab();
    let close_in_title = app.geo.top == header || width < 7;
    let end = limit.saturating_sub(usize::from(!close_in_title));
    let available = end.saturating_sub(start);
    let close_width = if close_in_title && available >= 3 {
        2
    } else {
        0
    };
    let dirty_width = if tab.doc.dirty() && available - close_width >= 3 {
        2
    } else {
        0
    };
    let text_room = available - dirty_width - close_width;
    let name = clipped(&clean(&tab.name()), text_room);
    let name_width = name.width();
    let padding = usize::from(name_width > 0 && name_width + 2 <= text_room);
    let label_width = name_width + dirty_width + close_width + 2 * padding;
    let x = ((width - label_width) / 2)
        .min(end.saturating_sub(label_width))
        .max(start);
    fill(buffer, rect(x, title_row, label_width, 1), palette.filename);
    put(
        buffer,
        x + padding,
        title_row,
        name_width,
        &name,
        palette.filename,
    );
    if dirty_width > 0 {
        put(
            buffer,
            x + padding + name_width + 1,
            title_row,
            1,
            "●",
            palette.filename.patch(palette.warning),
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
        hit(
            &mut app.hits,
            close_x,
            title_row,
            close_width,
            Action::CloseTabAt(app.active),
        );
    }

    if app.geo.top == header {
        return;
    }
    fill(buffer, rect(0, header, width, 1), palette.bar);
    if width < 7 {
        return;
    }
    let mut x = 1;
    let slots = (width.saturating_sub(6) / 13).max(1);
    let first = app.active.saturating_sub(slots - 1);
    if first > 0 {
        put(buffer, x, header, 2, "‹", palette.bar.patch(palette.accent));
        hit(&mut app.hits, x, header, 2, Action::PrevTab);
        x += 2;
    }
    let last = (first + slots).min(app.tabs.len());
    let next_width = if last < app.tabs.len() { 2 } else { 0 };
    let per_tab = ((width - x - next_width) / (last - first)).min(24);
    for index in first..last {
        let tab = &app.tabs[index];
        let close = if per_tab >= 6 { " × " } else { "×" };
        let prefix = if per_tab >= 4 { " " } else { "" };
        let text_room = per_tab - close.width() - prefix.len();
        let dirty = if tab.doc.dirty() && text_room > 2 {
            " ●"
        } else {
            ""
        };
        let name = clipped(&clean(&tab.name()), text_room - dirty.width());
        let style = if index == app.active {
            palette.base.patch(palette.accent)
        } else {
            palette.bar.patch(palette.quiet)
        };
        let label = format!("{prefix}{name}{dirty}");
        let drawn = put(buffer, x, header, per_tab, &label, style);
        hit(&mut app.hits, x, header, drawn, Action::Tab(index));
        x += drawn;
        let drawn = put(
            buffer,
            x,
            header,
            close.width(),
            close,
            style.patch(palette.accent),
        );
        hit(&mut app.hits, x, header, drawn, Action::CloseTabAt(index));
        x += drawn;
    }
    if last < app.tabs.len() && x < width {
        put(
            buffer,
            x,
            header,
            width - x,
            " ›",
            palette.bar.patch(palette.accent),
        );
        hit(
            &mut app.hits,
            x,
            header,
            (width - x).min(2),
            Action::NextTab,
        );
    }
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

fn draw_minimap(
    buffer: &mut Buffer,
    geo: Geometry,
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
        fill(buffer, rect(columns.start, y, columns.len(), 1), style);
        put(buffer, columns.start, y, 1, "│", style);
        for (index, &dots) in dots.iter().enumerate().filter(|(_, dots)| **dots != 0) {
            let symbol = char::from_u32(0x2800 + u32::from(dots)).expect("Braille pattern");
            put(
                buffer,
                columns.start + 1 + index,
                y,
                1,
                symbol.encode_utf8(&mut [0; 4]),
                style,
            );
        }
    }
}

fn draw_document(buffer: &mut Buffer, app: &mut App, palette: &Palette) -> Option<(u16, u16)> {
    let geo = app.geo;
    let tab = &mut app.tabs[app.active];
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
        Some(Overlay::Prompt(prompt)) if prompt.kind.search() => prompt.fields[0].text.as_str(),
        _ => "",
    };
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
        fill(buffer, rect(0, y, geo.width, 1), style);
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
            put(buffer, x, y, geo.gutter - x, &label, style.patch(ink));
        }
        let line = tab.view.line(&tab.doc, row.line);
        let left = if line.unwrapped() { horizontal } else { 0 };
        let right = left + geo.text_width();
        let end = line.end(row.part);
        let base_byte = tab.doc.text().char_to_byte(line.first());
        let glyphs: Vec<_> = line
            .glyphs_from(row.part, left)
            .take_while(|glyph| glyph.x < right)
            .skip_while(|glyph| glyph.x + glyph.width <= left)
            .collect();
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
                ink = ink.fg(palette.colors.syntax(*color, palette.light));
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
                ink = ink.patch(palette.selected);
            }
            let col = geo.gutter + glyph.x.saturating_sub(left);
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
                    rect(geo.gutter + x - left, y, 1, 1),
                    style.patch(palette.selected),
                );
            }
        }
        if row == caret && (left..right).contains(&caret_x) {
            cursor = Some(((geo.gutter + caret_x - left) as u16, y as u16));
        }
    }
    if let Some(map) = tab.view.minimap(&tab.doc, geo, app.config.tab_size) {
        draw_minimap(buffer, geo, palette, map, visible);
    }
    if let Some(bar) = tab.view.scrollbar(&tab.doc, geo) {
        let columns = geo.scrollbar_columns();
        let (thumb, track) = if columns.len() == 2 {
            ("██", " │")
        } else {
            ("▐", "│")
        };
        fill(
            buffer,
            rect(columns.start, geo.top, columns.len(), geo.rows),
            palette.bar,
        );
        for row in 0..geo.rows {
            let (symbol, ink) = if (bar.start..bar.start + bar.length).contains(&row) {
                (thumb, palette.accent)
            } else {
                (track, palette.quiet)
            };
            put(
                buffer,
                columns.start,
                geo.top + row,
                columns.len(),
                symbol,
                palette.bar.patch(ink),
            );
        }
    }
    cursor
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

fn draw_footer(buffer: &mut Buffer, app: &mut App, palette: &Palette) {
    let width = app.geo.width;
    let y = app.geo.height - 1;
    fill(buffer, rect(0, y, width, 1), palette.bar);
    let tab = &mut app.tabs[app.active];
    let column = tab.view.column(&tab.doc);
    let tab = app.tab();
    let position = format!("Ln {}  Col {}", tab.doc.line(tab.doc.cursor()) + 1, column);
    let mut right = if tab.doc.crlf {
        format!("CRLF  {position}")
    } else {
        position.clone()
    };
    if tab.doc.bom {
        right = format!("UTF-8 BOM  {right}");
    }
    if tab.read_only() {
        right = format!("Read-only  {right}");
    }
    if right.width() + 2 > width {
        right = if tab.read_only() && width >= 10 {
            "Read-only".into()
        } else {
            position
        };
    }
    let available = width.saturating_sub(right.width() + 1);
    if right.width() <= width {
        put(
            buffer,
            available,
            y,
            right.width(),
            &right,
            palette.bar.patch(palette.quiet),
        );
    }
    let actions = [
        ("Ctrl+S ", "Save", Action::Save),
        ("Ctrl+F ", "Find", Action::Find),
        ("F1 ", "Help", Action::Help),
    ];
    let (quit_key, quit_label) = ("Ctrl+Q ", "Close");
    let expanded_close_x = 1 + actions
        .iter()
        .map(|(key, label, _)| key.len() + label.len() + 3)
        .sum::<usize>();
    let show_shortcuts = expanded_close_x + quit_key.len() + quit_label.len() < available;
    let close_key = if show_shortcuts { quit_key } else { "" };
    let close_x = if show_shortcuts {
        Some(expanded_close_x)
    } else {
        available
            .checked_sub(quit_label.len() + 1)
            .filter(|&x| x > 0)
    };
    if let Some(status) = &app.status {
        let x = usize::from(width > 4);
        let space = available.saturating_sub(x + 1);
        // Long feedback takes the entire footer so the error stays actionable.
        if status.width() > space {
            fill(buffer, rect(0, y, width, 1), palette.bar);
            let text = clipped(&clean(status), width.saturating_sub(x));
            put(
                buffer,
                x,
                y,
                width - x,
                &text,
                palette.bar.patch(palette.warning),
            );
        } else {
            put(
                buffer,
                x,
                y,
                space,
                status,
                palette.bar.patch(palette.accent),
            );
        }
        if close_x.is_none_or(|close_x| x + status.width() + 2 > close_x) {
            return;
        }
    } else {
        let gap = if show_shortcuts { 3 } else { 2 };
        let end = close_x.map_or(available.saturating_sub(1), |close_x| {
            close_x.saturating_sub(gap)
        });
        let mut x = 1;
        let show_find = show_shortcuts
            || end
                >= x + actions
                    .iter()
                    .map(|(_, label, _)| label.len())
                    .sum::<usize>()
                    + gap * (actions.len() - 1);
        for (key, label, action) in actions {
            let key = if show_shortcuts { key } else { "" };
            if action == Action::Find && !show_find {
                continue;
            }
            if x + key.len() + label.len() > end {
                break;
            }
            x += footer_button(buffer, &mut app.hits, (x, y), key, label, action, palette) + gap;
        }
    }
    if let Some(x) = close_x {
        footer_button(
            buffer,
            &mut app.hits,
            (x, y),
            close_key,
            quit_label,
            Action::Quit,
            palette,
        );
    }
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
        let width = usize::from(self.area.width);
        let margin = usize::from(width > 2);
        let available = width.saturating_sub(margin + if width > 14 { 6 } else { 0 });
        self.text(margin, 0, &clipped(title, available), self.palette.accent);
        if width > 14 {
            self.text(width - 5, 0, "Esc", self.palette.quiet);
            self.hit(width - 5, 0, 4, Action::CloseDialog);
        }
    }

    fn buttons(
        &mut self,
        y: usize,
        labels: &[&str],
        focus: Option<usize>,
        action: impl Fn(usize) -> Action,
    ) {
        let width = usize::from(self.area.width);
        let room = width.saturating_sub(1);
        let total: usize = labels.iter().map(|label| label.width() + 3).sum();
        let mut x = 1;
        if total > room && room < labels.len() * 5 {
            let index = focus.unwrap_or(0).min(labels.len() - 1);
            let used = self.text(x, y, &clipped(labels[index], room), self.palette.selected);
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
            let style = if focus == Some(index) {
                self.palette.selected
            } else {
                self.palette.field.patch(self.palette.accent)
            };
            let used = self.text(x, y, &label, style);
            self.hit(x, y, used, action(index));
            x += used + 1;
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
        let width = usize::from(self.area.width).saturating_sub(x + 1);
        if width == 0 {
            return None;
        }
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
        if height == 1 {
            if prompt.focus < count {
                return self.field(prompt.focus, 0, 0, &prompt.fields[prompt.focus], true);
            }
            self.buttons(0, prompt.kind.buttons(), button_focus, Action::Submit);
            return None;
        }
        self.title(prompt.kind.title());
        let can_show_fields = height > count;
        let labels = if width > 24 {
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
            if labels > 1 {
                self.text(1, y, label, self.palette.quiet);
            }
            cursor = cursor.or(self.field(
                index,
                y,
                labels,
                &prompt.fields[index],
                index == prompt.focus,
            ));
        }
        if height > count + 1 || button_focus.is_some() {
            self.buttons(
                (count + 1).min(height - 1),
                prompt.kind.buttons(),
                button_focus.or(Some(0)),
                Action::Submit,
            );
        }
        if let Some(error) = &prompt.error {
            let y = (count + 2).min(height - 1);
            if height > count + 2 {
                self.text(
                    1,
                    y,
                    &clipped(error, width.saturating_sub(2)),
                    self.palette.warning,
                );
            } else if height > 2 && button_focus.is_none() {
                fill(
                    self.buffer,
                    rect(self.area.x.into(), usize::from(self.area.y) + y, width, 1),
                    self.palette.panel,
                );
                self.text(
                    1,
                    y,
                    &clipped(error, width.saturating_sub(2)),
                    self.palette.warning,
                );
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
        let field_x = if width > 24 { 7 } else { 1 };
        if field_x > 1 {
            self.text(1, 1, "Path", self.palette.quiet);
        }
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
            self.text(field_x, y, &clipped(name, room), style);
            self.hit(field_x, y, room, Action::CompletePath(index));
            y += 1;
        }
        if y < height {
            self.buttons(y, prompt.kind.buttons(), Some(0), Action::Submit);
            y += 1;
        }
        if y < height {
            let (hint, ink) = match &prompt.error {
                Some(error) => (error.as_str(), self.palette.warning),
                None if !visible.is_empty() && completion.selected.is_some() && !button_focused => {
                    ("↑↓ Navigate   Tab/Enter Complete", self.palette.quiet)
                }
                None if !visible.is_empty() => ("↑↓ Navigate   Tab Complete", self.palette.quiet),
                None if prompt.fields[0].text.is_empty() => {
                    ("Type / to browse from root", self.palette.quiet)
                }
                None => ("Enter to submit the path", self.palette.quiet),
            };
            let total = completion.choices.len();
            let count = if prompt.error.is_none() && !visible.is_empty() && visible.len() < total {
                format!("{}–{}/{total}", visible.start + 1, visible.end)
            } else {
                String::new()
            };
            let mut room = width.saturating_sub(2);
            if !count.is_empty() && count.width() + 2 < room {
                self.text(width - count.width() - 1, y, &count, self.palette.quiet);
                room -= count.width() + 2;
            }
            self.text(1, y, &clipped(hint, room), ink);
        }
        cursor
    }
}

fn panel(area: Rect, width: usize, height: usize, below: bool) -> Rect {
    let w = width.min(usize::from(area.width).saturating_sub(2).max(1));
    let h = height.min(usize::from(area.height).saturating_sub(2).max(1));
    let x = (usize::from(area.width) - w) / 2;
    let y = if below {
        usize::from(area.height).saturating_sub(h + 2)
    } else {
        (usize::from(area.height) - h) / 2
    };
    rect(x, y, w, h)
}

fn draw_overlay(
    buffer: &mut Buffer,
    app: &mut App,
    palette: &Palette,
    area: Rect,
) -> Option<(u16, u16)> {
    let overlay = app.overlay.as_mut()?;
    let bounds = match overlay {
        Overlay::Prompt(prompt) => match &prompt.completion {
            Some(completion) => {
                let mut bounds = panel(area, 66, 4 + PATH_SUGGESTION_ROWS, true);
                bounds.height = bounds
                    .height
                    .min((4 + completion.choices.len().min(PATH_SUGGESTION_ROWS)) as u16);
                bounds
            }
            None => panel(area, 66, prompt.kind.fields().len() + 3, true),
        },
        Overlay::Appearance(_) => panel(area, 76, if area.width < 68 { 21 } else { 15 }, false),
        Overlay::Confirm { .. } => panel(area, 47, 3, false),
        Overlay::Help { .. } => panel(area, 70, HELP.len() + 2, false),
        Overlay::Menu { kind, .. } => {
            let width = usize::from(area.width).min(32);
            let action = match kind {
                Menu::File => Action::FileMenu,
                Menu::Edit => Action::EditMenu,
                Menu::View => Action::ViewMenu,
            };
            let x = app
                .hits
                .iter()
                .find(|h| h.action == action)
                .map_or(0, |h| usize::from(h.area.x))
                .min(usize::from(area.width) - width);
            let y = app
                .geo
                .header
                .min(usize::from(area.height.saturating_sub(1)));
            rect(
                x,
                y,
                width,
                kind.entries().len().min(usize::from(area.height) - y),
            )
        }
    };
    app.overlay_area = Some(bounds);
    app.hits.retain(|hit| !bounds.intersects(hit.area));
    fill(buffer, bounds, palette.panel);
    let mut dialog = Dialog {
        buffer,
        hits: &mut app.hits,
        area: bounds,
        palette,
    };
    match overlay {
        Overlay::Prompt(prompt) if prompt.completion.is_some() => {
            return dialog.path_prompt(prompt)
        }
        Overlay::Prompt(prompt) => return dialog.prompt(prompt),
        Overlay::Appearance(editor) => appearance::draw(&mut dialog, editor),
        Overlay::Confirm { pending, index } => {
            let count = app.tabs.iter().filter(|tab| tab.doc.dirty()).count();
            let title = match *pending {
                Pending::Close(tab) => format!("Save changes to {}?", app.tabs[tab].name()),
                Pending::Quit if count > 1 => format!("Save changes in {count} tabs?"),
                _ => "Save unsaved changes?".into(),
            };
            if bounds.height > 1 {
                dialog.title(&title);
            }
            dialog.buttons(
                usize::from(bounds.height.saturating_sub(1)),
                &["Save", "Discard", "Cancel"],
                Some(*index),
                Action::Confirm,
            );
        }
        Overlay::Menu {
            kind,
            index,
            offset,
        } => {
            let entries = kind.entries();
            let height = usize::from(bounds.height).max(1);
            if *index < *offset {
                *offset = *index;
            }
            if *index >= *offset + height {
                *offset = *index + 1 - height;
            }
            for (row, &(label, shortcut, action)) in
                entries.iter().skip(*offset).take(height).enumerate()
            {
                let width = usize::from(bounds.width);
                let selected = *index == row + *offset;
                let style = if selected {
                    palette.selected
                } else {
                    Style::default()
                };
                if selected {
                    fill(
                        dialog.buffer,
                        rect(bounds.x.into(), usize::from(bounds.y) + row, width, 1),
                        palette.panel.patch(style),
                    );
                }
                let indicator = match action {
                    Action::Numbers => Some(app.config.line_numbers),
                    Action::Wrap => Some(app.config.word_wrap),
                    Action::Mouse => Some(app.config.mouse),
                    Action::Syntax => Some(app.config.syntax),
                    Action::Minimap => Some(app.config.minimap),
                    _ => None,
                };
                let label = indicator.map_or_else(
                    || label.to_owned(),
                    |on| format!("{label}  {}", if on { "On" } else { "Off" }),
                );
                let key = if width > 23 { shortcut } else { "" };
                dialog.text(
                    1,
                    row,
                    &clipped(&label, width.saturating_sub(key.len() + 3)),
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
        }
        Overlay::Help { offset } => {
            dialog.title("Keyboard & mouse");
            let width = usize::from(bounds.width);
            let height = usize::from(bounds.height);
            let visible = height.saturating_sub(2);
            *offset = (*offset).min(HELP.len().saturating_sub(visible.max(1)));
            for (row, &(key, meaning)) in HELP.iter().skip(*offset).take(visible).enumerate() {
                if width >= 52 {
                    dialog.text(1, row + 1, key, palette.accent);
                    dialog.text(24, row + 1, &clipped(meaning, width - 25), Style::default());
                } else {
                    let key_width = key.width().min(width.saturating_sub(2) / 2);
                    let left = clipped(key, key_width);
                    dialog.text(1, row + 1, &left, palette.accent);
                    let start = key_width + 3;
                    dialog.text(
                        start,
                        row + 1,
                        &clipped(meaning, width.saturating_sub(start + 1)),
                        Style::default(),
                    );
                }
            }
            if visible < HELP.len() && height > 1 {
                let y = height - 1;
                dialog.text(1, y, "↑ Earlier   ↓ More", palette.quiet);
                dialog.hit(1, y, 9, Action::HelpUp);
                dialog.hit(12, y, 6, Action::HelpDown);
            }
        }
    }
    None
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
    let cursor = draw_document(buffer, app, &palette);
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
        for (width, height, header) in [(48, 12, 1), (55, 9, 1), (55, 10, 3), (84, 19, 3)] {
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
                assert_eq!(filename_x, 37);
                app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
                terminal.draw(|frame| render(frame, &mut app)).unwrap();
                let dirty = &terminal.backend().buffer()[(45, title_row)];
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
        let mut terminal = Terminal::new(TestBackend::new(55, 10)).unwrap();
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
}
