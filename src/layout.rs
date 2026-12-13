use crate::{config::Config, document::Document};
use std::{cell::OnceCell, collections::HashMap, ops::Range};
use unicode_linebreak::linebreaks;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

mod minimap;
pub use minimap::{Minimap, MINIMAP_COLUMNS};

const MAX_WRAP_BYTES: usize = 1024 * 1024;
/// Unwrapped lines at least this long get a position index unless they are plain ASCII.
const INDEX_BYTES: usize = 16 * 1024;
const GRAPHEMES_PER_CHECKPOINT: usize = 1024;
pub const MASCOT_HEADER_ROWS: usize = 3;

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Row {
    pub line: usize,
    pub part: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub width: usize,
    pub height: usize,
    pub gutter: usize,
    pub rows: usize,
    pub header: usize,
    pub top: usize,
    scrollbar: bool,
    minimap: usize,
}

impl Geometry {
    pub fn new(
        width: usize,
        height: usize,
        lines: usize,
        numbers: bool,
        tabs: bool,
        mascot: bool,
    ) -> Self {
        let digits = lines.to_string().len();
        let gutter = if numbers && width > digits + 9 {
            digits + 3
        } else {
            0
        };
        // The 3-row mascot costs two rows, so short terminals use the 1-row header.
        let header = if mascot && width >= 55 && height >= 24 {
            MASCOT_HEADER_ROWS
        } else {
            1
        };
        let top = header + usize::from(tabs && height >= 5);
        Self {
            width,
            height,
            gutter,
            header,
            top,
            rows: height.saturating_sub(top + 1),
            scrollbar: false,
            minimap: 0,
        }
    }
    pub fn text_width(self) -> usize {
        self.width
            .saturating_sub(self.gutter + self.minimap + self.scrollbar_width())
            .max(1)
    }

    fn scrollbar_width(self) -> usize {
        if self.scrollbar {
            self.width
                .saturating_sub(self.gutter + self.minimap + 2)
                .min(2)
        } else {
            0
        }
    }

    pub fn scrollbar_columns(self) -> Range<usize> {
        self.width - self.scrollbar_width()..self.width
    }

    pub fn minimap_columns(self) -> Range<usize> {
        let end = self.scrollbar_columns().start;
        end - self.minimap..end
    }

    pub fn can_show_minimap(self) -> bool {
        self.rows >= 4 && self.width >= self.gutter + MINIMAP_COLUMNS + 35
    }

    fn can_show_scrollbar(self) -> bool {
        self.width >= self.gutter + self.minimap + 3 && self.rows >= 2
    }
}

#[derive(Clone, Copy)]
pub struct Scrollbar {
    pub start: usize,
    pub length: usize,
    height: usize,
    max_offset: usize,
}

impl Scrollbar {
    pub fn new(height: usize, total: usize, max_offset: usize, offset: usize) -> Option<Self> {
        if height < 2 || max_offset == 0 {
            return None;
        }
        let minimum = if height >= 4 { 2 } else { 1 };
        let length = scale(total - max_offset, height, total).clamp(minimum, height - 1);
        let start = scale(offset.min(max_offset), height - length, max_offset);
        Some(Self {
            start,
            length,
            height,
            max_offset,
        })
    }

    pub fn contains(self, row: usize) -> bool {
        (self.start..self.start + self.length).contains(&row)
    }

    pub fn offset(self, row: usize, grab: usize) -> usize {
        let travel = self.height - self.length;
        let row = row.saturating_sub(grab.min(self.length - 1)).min(travel);
        scale(row, self.max_offset, travel)
    }
}

fn scale(value: usize, numerator: usize, denominator: usize) -> usize {
    ((value as u128 * numerator as u128 + denominator as u128 / 2) / denominator as u128) as usize
}

pub struct Glyph<'a> {
    pub text: &'a str,
    pub chars: Range<usize>,
    pub byte: usize,
    pub bytes: usize,
    pub x: usize,
    pub width: usize,
}

fn display(value: &str) -> &str {
    if value == "\t" {
        ""
    } else if value.chars().any(char::is_control) {
        "�"
    } else if value.width() == 0 {
        "◌"
    } else {
        value
    }
}

fn glyph_width(value: &str, x: usize, tab: usize, limit: usize) -> usize {
    if value == "\t" {
        (tab - x % tab).min(limit)
    } else {
        display(value).width().min(limit)
    }
}

struct Segment {
    bytes: Range<usize>,
    chars: Range<usize>,
    /// Graphemes in the line before this row, when the line was wrapped.
    graphemes: usize,
}

/// A grapheme boundary with its position, so long lines can be read from the middle.
#[derive(Clone, Copy)]
struct Checkpoint {
    byte: usize,
    char: usize,
    x: usize,
    graphemes: usize,
}

pub struct Line {
    pub text: String,
    segments: Vec<Segment>,
    start: usize,
    tab: usize,
    limit: usize,
    simple: bool,
    index: OnceCell<Vec<Checkpoint>>,
    /// Graphemes counted while wrapping, or zero when the line was not wrapped.
    graphemes: usize,
}

impl Line {
    pub fn new(text: String, start: usize, chars: usize, tab: usize, wrap: Option<usize>) -> Self {
        let wrap = wrap.filter(|_| text.len() <= MAX_WRAP_BYTES);
        let simple = text.bytes().all(|byte| matches!(byte, b' '..=b'~'));
        let mut segments = Vec::new();
        let mut graphemes = 0;
        if let Some(width) = wrap.filter(|&width| chars >= width.div_ceil(tab.max(2))) {
            let opportunities: Vec<_> = linebreaks(&text).map(|(byte, _)| byte).collect();
            let (mut byte, mut offset) = (0, start);
            while byte < text.len() {
                let (mut end_byte, mut end_char, mut x) = (byte, offset, 0);
                let mut counted = 0;
                let mut last_break = None;
                let mut breaks = opportunities[opportunities.partition_point(|&b| b <= byte)..]
                    .iter()
                    .peekable();
                for grapheme in text[byte..].graphemes(true) {
                    let cells = glyph_width(grapheme, x, tab, width);
                    if x + cells > width {
                        if let Some((boundary, character, count)) = last_break {
                            end_byte = boundary;
                            end_char = character;
                            counted = count;
                        }
                        break;
                    }
                    x += cells;
                    end_byte += grapheme.len();
                    end_char += grapheme.chars().count();
                    counted += 1;
                    while breaks.peek().is_some_and(|&&b| b <= end_byte) {
                        if breaks.next() == Some(&end_byte) {
                            last_break = Some((end_byte, end_char, counted));
                        }
                    }
                }
                segments.push(Segment {
                    bytes: byte..end_byte,
                    chars: offset..end_char,
                    graphemes,
                });
                graphemes += counted;
                byte = end_byte;
                offset = end_char;
                if byte == text.len() && x == width {
                    segments.push(Segment {
                        bytes: byte..byte,
                        chars: offset..offset,
                        graphemes,
                    });
                }
            }
        }
        if segments.is_empty() {
            segments.push(Segment {
                bytes: 0..text.len(),
                chars: start..start + chars,
                graphemes: 0,
            });
        }
        Self {
            text,
            segments,
            start,
            tab,
            limit: wrap.unwrap_or(usize::MAX),
            simple,
            index: OnceCell::new(),
            graphemes,
        }
    }

    /// Builds the index in one pass the first time a long, unwrapped line needs it.
    fn index(&self) -> Option<&[Checkpoint]> {
        if self.simple || !self.unwrapped() || self.text.len() < INDEX_BYTES {
            return None;
        }
        Some(self.index.get_or_init(|| {
            let mut index = Vec::new();
            let (mut char, mut x) = (self.start, 0);
            for (graphemes, (byte, value)) in self.text.grapheme_indices(true).enumerate() {
                if graphemes % GRAPHEMES_PER_CHECKPOINT == 0 {
                    index.push(Checkpoint {
                        byte,
                        char,
                        x,
                        graphemes,
                    });
                }
                x += glyph_width(value, x, self.tab, self.limit);
                char += value.chars().count();
            }
            index
        }))
    }

    /// The latest checkpoint accepted by `before`, or the start of the row.
    fn checkpoint(&self, part: usize, before: impl Fn(&Checkpoint) -> bool) -> Checkpoint {
        let segment = &self.segments[part];
        self.index()
            .and_then(|index| {
                index
                    .partition_point(|checkpoint| before(checkpoint))
                    .checked_sub(1)
                    .map(|found| index[found])
            })
            .unwrap_or(Checkpoint {
                byte: segment.bytes.start,
                char: segment.chars.start,
                x: 0,
                graphemes: 0,
            })
    }

    /// Counts the graphemes before `cursor` when the line is wrapped or indexed.
    pub fn graphemes_before(&self, cursor: usize) -> Option<usize> {
        let checkpoint = if self.segments.len() > 1 {
            let segment = &self.segments[self.part_at(cursor)];
            Checkpoint {
                byte: segment.bytes.start,
                char: segment.chars.start,
                x: 0,
                graphemes: segment.graphemes,
            }
        } else {
            self.index()?;
            self.checkpoint(0, |checkpoint| checkpoint.char <= cursor)
        };
        let mut at = checkpoint.char;
        let rest = self.text[checkpoint.byte..]
            .graphemes(true)
            .take_while(|value| {
                let before = at < cursor;
                at += value.chars().count();
                before
            })
            .count();
        Some(checkpoint.graphemes + rest)
    }

    pub fn glyphs(&self, part: usize) -> impl Iterator<Item = Glyph<'_>> {
        self.glyphs_from(part, 0)
    }

    pub fn glyphs_from(&self, part: usize, left: usize) -> impl Iterator<Item = Glyph<'_>> {
        let start = if self.simple {
            let segment = &self.segments[part];
            let skip = left.min(segment.bytes.len());
            Checkpoint {
                byte: segment.bytes.start + skip,
                char: segment.chars.start + skip,
                x: skip,
                graphemes: 0,
            }
        } else {
            self.checkpoint(part, |checkpoint| checkpoint.x <= left)
        };
        self.glyphs_at(part, start)
    }

    fn glyphs_at(&self, part: usize, start: Checkpoint) -> impl Iterator<Item = Glyph<'_>> {
        let segment = &self.segments[part];
        let (mut at, mut x) = (start.char, start.x);
        self.text[start.byte..segment.bytes.end]
            .grapheme_indices(true)
            .map(move |(byte, value)| {
                let width = glyph_width(value, x, self.tab, self.limit);
                let end = at + value.chars().count();
                let text = display(value);
                let glyph = Glyph {
                    text: if text.width() > width { "�" } else { text },
                    chars: at..end,
                    byte: start.byte + byte,
                    bytes: value.len(),
                    x,
                    width,
                };
                at = end;
                x += width;
                glyph
            })
    }

    pub fn end(&self, part: usize) -> usize {
        self.segments[part].chars.end
    }
    pub fn start(&self, part: usize) -> usize {
        self.segments[part].chars.start
    }
    pub fn first(&self) -> usize {
        self.start
    }
    pub fn unwrapped(&self) -> bool {
        self.limit == usize::MAX
    }

    pub fn parts(&self) -> usize {
        self.segments.len()
    }

    fn part_at(&self, cursor: usize) -> usize {
        self.segments
            .partition_point(|segment| segment.chars.start <= cursor)
            .saturating_sub(1)
    }

    fn caret(&self, cursor: usize) -> (usize, usize) {
        let part = self.part_at(cursor);
        if self.simple {
            return (part, cursor - self.start(part));
        }
        let start = self.checkpoint(part, |checkpoint| checkpoint.char <= cursor);
        let x = self
            .glyphs_at(part, start)
            .take_while(|glyph| glyph.chars.end <= cursor)
            .last()
            .map_or(start.x, |glyph| glyph.x + glyph.width);
        (part, x)
    }

    pub fn hit(&self, part: usize, x: usize) -> (usize, usize) {
        if self.simple {
            let at = self.start(part) + x.min(self.segments[part].chars.len());
            return (at, at);
        }
        let start = self.checkpoint(part, |checkpoint| checkpoint.x <= x);
        for glyph in self.glyphs_at(part, start) {
            if x < glyph.x + glyph.width {
                let point = if x - glyph.x >= glyph.width.div_ceil(2) {
                    glyph.chars.end
                } else {
                    glyph.chars.start
                };
                return (point, glyph.chars.start);
            }
        }
        let end = self.end(part);
        (end, end)
    }
}

type LayoutKey = (u64, usize, Option<usize>);

#[derive(Default)]
pub struct View {
    pub top: Row,
    pub left: usize,
    pub preferred: Option<usize>,
    pub affinity: Option<Row>,
    cache_key: Option<LayoutKey>,
    lines: HashMap<usize, Line>,
    last_top: Option<(usize, Row)>,
    scrollbar_fit: Option<(LayoutKey, usize, bool)>,
    minimap: Option<Minimap>,
}

impl View {
    pub fn prepare(&mut self, doc: &Document, mut geo: Geometry, conf: &Config) -> Geometry {
        if conf.minimap && geo.can_show_minimap() {
            geo.minimap = MINIMAP_COLUMNS + 1;
        }
        let key = |geo: Geometry| {
            (
                doc.revision(),
                conf.tab_size,
                conf.word_wrap.then_some(geo.text_width()),
            )
        };
        if geo.can_show_scrollbar() {
            let narrow = Geometry {
                scrollbar: true,
                ..geo
            };
            geo.scrollbar = doc.text().len_lines() > geo.rows
                || conf.word_wrap && self.wrap_overflows(doc, key(geo), key(narrow), geo.rows);
        }
        self.set_layout(key(geo));
        self.top.line = self.top.line.min(doc.text().len_lines() - 1);
        let top = self.top;
        self.top.part = top.part.min(self.parts(doc, top.line) - 1);
        geo
    }

    fn set_layout(&mut self, key: LayoutKey) {
        if self.cache_key != Some(key) {
            self.lines.clear();
            self.last_top = None;
            self.cache_key = Some(key);
        }
    }

    /// Whether wrapped text overflows at full width. The narrow layout, which a
    /// scrollbar needs anyway, often proves it without laying out the text twice.
    fn wrap_overflows(
        &mut self,
        doc: &Document,
        key: LayoutKey,
        narrow: LayoutKey,
        height: usize,
    ) -> bool {
        if let Some((cached_key, cached_height, overflows)) = self.scrollbar_fit {
            if (cached_key, cached_height) == (key, height) {
                return overflows;
            }
        }
        let overflows = self.narrow_proves_overflow(doc, narrow, key, height) || {
            self.set_layout(key);
            self.last_top(doc, height) != Row::default()
        };
        self.scrollbar_fit = Some((key, height, overflows));
        overflows
    }

    /// Each row holds at most `width` graphemes, so a wrapped line needs at least
    /// graphemes ÷ width rows at full width.
    fn narrow_proves_overflow(
        &mut self,
        doc: &Document,
        narrow: LayoutKey,
        key: LayoutKey,
        height: usize,
    ) -> bool {
        let Some(width) = key.2 else {
            return false;
        };
        self.set_layout(narrow);
        let mut rows = 0;
        for line in 0..doc.text().len_lines() {
            rows += if self.parts(doc, line) > 1 {
                self.line(doc, line).graphemes.div_ceil(width).max(1)
            } else {
                1
            };
            if rows > height {
                return true;
            }
        }
        false
    }

    fn last_top(&mut self, doc: &Document, height: usize) -> Row {
        if let Some((cached_height, row)) = self.last_top {
            if cached_height == height {
                return row;
            }
        }
        let line = doc.text().len_lines() - 1;
        let row = if self.cache_key.expect("view prepared").2.is_none() {
            Row {
                line: line.saturating_sub(height.saturating_sub(1)),
                part: 0,
            }
        } else {
            let part = self.parts(doc, line) - 1;
            self.shift(
                doc,
                Row { line, part },
                -(height.saturating_sub(1) as isize),
            )
        };
        self.last_top = Some((height, row));
        row
    }

    pub fn clamp_scroll(&mut self, doc: &Document, geo: Geometry) {
        if geo.can_show_scrollbar() {
            let last = if geo.scrollbar {
                self.last_top(doc, geo.rows)
            } else {
                Row::default()
            };
            self.top = self.top.min(last);
        }
    }

    fn scroll_offset(&mut self, doc: &Document, row: Row, wrap: Option<usize>) -> usize {
        match wrap {
            // A wrapped position combines character progress with one row's weight per line.
            // This keeps jumps useful without laying out the entire document on each edit.
            Some(width) => {
                row.line * width
                    + if row.part == 0 {
                        doc.text().line_to_char(row.line)
                    } else {
                        self.line(doc, row.line).start(row.part)
                    }
            }
            None => row.line,
        }
    }

    pub fn scrollbar(&mut self, doc: &Document, geo: Geometry) -> Option<Scrollbar> {
        if !geo.scrollbar {
            return None;
        }
        let wrap = self.cache_key.expect("view prepared").2;
        let last = self.last_top(doc, geo.rows);
        let max_offset = self.scroll_offset(doc, last, wrap);
        let total = wrap.map_or(doc.text().len_lines(), |width| {
            doc.text().len_lines() * width + doc.text().len_chars()
        });
        Scrollbar::new(
            geo.rows,
            total,
            max_offset,
            self.scroll_offset(doc, self.top.min(last), wrap),
        )
    }

    pub fn scroll_to_offset(&mut self, doc: &Document, geo: Geometry, offset: usize) {
        let last = self.last_top(doc, geo.rows);
        let wrap = self.cache_key.expect("view prepared").2;
        if offset >= self.scroll_offset(doc, last, wrap) {
            self.top = last;
        } else if let Some(width) = wrap {
            let (mut low, mut high) = (0, last.line + 1);
            while low + 1 < high {
                let mid = low + (high - low) / 2;
                if mid * width + doc.text().line_to_char(mid) <= offset {
                    low = mid;
                } else {
                    high = mid;
                }
            }
            let part = if self.parts(doc, low) > 1 {
                self.line(doc, low).part_at(offset - low * width)
            } else {
                0
            };
            self.top = Row { line: low, part };
        } else {
            self.top = Row {
                line: offset,
                part: 0,
            };
        }
    }

    pub fn minimap(&mut self, doc: &Document, geo: Geometry, tab: usize) -> Option<&Minimap> {
        if geo.minimap == 0 {
            self.minimap = None;
            return None;
        }
        let key = (doc.revision(), geo.rows, tab);
        if self.minimap.as_ref().is_none_or(|map| map.key != key) {
            self.minimap = Some(Minimap::new(doc, key));
        }
        self.minimap.as_ref()
    }

    pub fn scroll_to_line(&mut self, doc: &Document, geo: Geometry, line: usize) {
        self.top = self.shift(doc, Row { line, part: 0 }, -((geo.rows / 2) as isize));
        self.clamp_scroll(doc, geo);
    }

    pub fn line(&mut self, doc: &Document, line: usize) -> &Line {
        if self.lines.len() >= 256 && !self.lines.contains_key(&line) {
            self.lines.clear();
        }
        let (_, tab, wrap) = self.cache_key.expect("view prepared");
        self.lines.entry(line).or_insert_with(|| {
            let range = doc.line_range(line);
            let len = range.len();
            Line::new(
                doc.text().slice(range.clone()).to_string(),
                range.start,
                len,
                tab,
                wrap,
            )
        })
    }

    fn parts(&mut self, doc: &Document, line: usize) -> usize {
        let (_, tab, wrap) = self.cache_key.expect("view prepared");
        let Some(width) = wrap else { return 1 };
        if let Some(layout) = self.lines.get(&line) {
            return layout.parts();
        }
        // The Rope slice includes up to two newline bytes. Lines outside these
        // bounds can be counted without allocating a line layout.
        let text = doc.text().line(line);
        if text.len_bytes() > MAX_WRAP_BYTES + 2 || text.len_chars() < width.div_ceil(tab.max(2)) {
            1
        } else {
            self.line(doc, line).parts()
        }
    }

    /// The one-based grapheme column of the caret.
    pub fn column(&mut self, doc: &Document) -> usize {
        let cursor = doc.cursor();
        let line = self.line(doc, doc.line(cursor));
        line.graphemes_before(cursor)
            .map_or_else(|| doc.column(), |count| count + 1)
    }

    pub fn caret(&mut self, doc: &Document) -> (Row, usize) {
        let cursor = doc.cursor();
        let number = doc.line(cursor);
        let affinity = self.affinity;
        let line = self.line(doc, number);
        if let Some(row) = affinity.filter(|r| r.line == number && r.part < line.parts()) {
            if cursor == line.end(row.part) && row.part + 1 < line.parts() {
                let x = line.glyphs(row.part).last().map_or(0, |g| g.x + g.width);
                // A completely filled row has no cell for a trailing caret.
                if x < line.limit {
                    return (row, x);
                }
            }
        }
        let (part, x) = line.caret(cursor);
        (Row { line: number, part }, x)
    }

    pub fn shift(&mut self, doc: &Document, mut row: Row, amount: isize) -> Row {
        for _ in 0..amount.unsigned_abs() {
            if amount >= 0 {
                if row.part + 1 < self.parts(doc, row.line) {
                    row.part += 1;
                } else if row.line + 1 < doc.text().len_lines() {
                    row.line += 1;
                    row.part = 0;
                } else {
                    break;
                }
            } else if row.part > 0 {
                row.part -= 1;
            } else if row.line > 0 {
                row.line -= 1;
                row.part = self.parts(doc, row.line) - 1;
            } else {
                break;
            }
        }
        row
    }

    pub fn rows(&mut self, doc: &Document, count: usize) -> Vec<Row> {
        let mut result = Vec::with_capacity(count);
        let mut row = self.top;
        for _ in 0..count {
            result.push(row);
            let next = self.shift(doc, row, 1);
            if next == row {
                break;
            }
            row = next;
        }
        result
    }

    pub fn reveal(&mut self, doc: &Document, geo: Geometry) {
        let (row, x) = self.caret(doc);
        if row < self.top {
            self.top = row;
        } else if row > self.shift(doc, self.top, geo.rows.saturating_sub(1) as isize) {
            self.top = self.shift(doc, row, -(geo.rows.saturating_sub(1) as isize));
        }
        if !self.line(doc, row.line).unwrapped() {
            self.left = 0;
        } else if x < self.left {
            self.left = x;
        } else if x >= self.left + geo.text_width() {
            self.left = x + 1 - geo.text_width();
        }
    }

    pub fn vertical(&mut self, doc: &Document, amount: isize) -> usize {
        let (row, x) = self.caret(doc);
        let goal = *self.preferred.get_or_insert(x);
        let target = self.shift(doc, row, amount);
        self.affinity = Some(target);
        self.line(doc, target.line).hit(target.part, goal).0
    }

    pub fn hit(
        &mut self,
        doc: &Document,
        geo: Geometry,
        x: usize,
        y: usize,
    ) -> (Row, usize, usize) {
        let steps = y.saturating_sub(geo.top);
        let mut row = self.top;
        for _ in 0..steps {
            let next = self.shift(doc, row, 1);
            if next == row {
                let end = doc.text().len_chars();
                return (row, end, end);
            }
            row = next;
        }
        let left = self.left;
        let line = self.line(doc, row.line);
        let x = x.saturating_sub(geo.gutter) + if line.unwrapped() { left } else { 0 };
        let (cursor, word) = line.hit(row.part, x);
        (row, cursor, word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ropey::Rope;

    #[test]
    fn scrollbar_reaches_the_last_wrapped_row_and_back() {
        let doc = Document::new(
            Rope::from_str(&"long wrapped text ".repeat(60)),
            false,
            false,
        );
        let config = Config::default();
        let dimensions = Geometry::new(18, 8, 1, false, false, true);
        let mut view = View::default();
        let geo = view.prepare(&doc, dimensions, &config);
        assert_eq!(geo.scrollbar_columns(), 16..18);
        assert_eq!(geo.text_width(), 16);
        let start = view.scrollbar(&doc, geo).unwrap();
        assert_eq!(start.start, 0);

        view.scroll_to_offset(&doc, geo, start.offset(geo.rows - 1, 0));
        let end = view.scrollbar(&doc, geo).unwrap();
        assert_eq!(end.start + end.length, geo.rows);
        assert!(view.top.part > 0);
        assert_eq!(
            view.rows(&doc, geo.rows).last().unwrap().part + 1,
            view.line(&doc, 0).parts()
        );

        view.scroll_to_offset(&doc, geo, end.offset(0, 0));
        assert_eq!(view.top, Row::default());
    }

    #[test]
    fn wrapped_scrollbar_decision_matches_a_full_width_layout() {
        let config = Config::default();
        let samples = ["word ", "界", "\tab ", "x", "longerword ", "e\u{301} "];
        for sample in samples {
            for repeat in (1..400).step_by(7) {
                let text = format!("{}\nnext", sample.repeat(repeat));
                let doc = Document::new(Rope::from_str(&text), false, false);
                for (width, height) in [(12, 6), (20, 8), (33, 5), (47, 12)] {
                    let dimensions = Geometry::new(width, height, 2, false, false, false);
                    let mut reference = View::default();
                    let key = (
                        doc.revision(),
                        config.tab_size,
                        Some(dimensions.text_width()),
                    );
                    reference.set_layout(key);
                    let expected = dimensions.can_show_scrollbar()
                        && reference.last_top(&doc, dimensions.rows) != Row::default();
                    let geo = View::default().prepare(&doc, dimensions, &config);
                    assert_eq!(
                        geo.scrollbar, expected,
                        "{sample:?}×{repeat} at {width}×{height}"
                    );
                }
            }
        }
    }

    #[test]
    fn files_that_fit_keep_the_full_text_width() {
        let doc = Document::new(Rope::from_str("short\n"), false, false);
        let config = Config::default();
        let dimensions = Geometry::new(18, 8, 2, false, false, true);
        let mut view = View::default();
        let geo = view.prepare(&doc, dimensions, &config);
        assert_eq!(geo.text_width(), 18);
        assert!(view.scrollbar(&doc, geo).is_none());
    }

    #[test]
    fn minimap_reserves_space_and_maps_the_whole_document() {
        let doc = Document::new(Rope::from_str(&"hello\n".repeat(1_000)), false, false);
        let config = Config {
            minimap: true,
            ..Config::default()
        };
        let dimensions = |width| Geometry::new(width, 10, 1_001, false, false, false);
        let mut view = View::default();
        let geo = view.prepare(&doc, dimensions(80), &config);
        assert_eq!(geo.minimap_columns(), 65..78);
        assert_eq!(geo.scrollbar_columns(), 78..80);
        assert_eq!(geo.text_width(), 65);
        let map = view.minimap(&doc, geo, config.tab_size).unwrap();
        assert_eq!(map.line_at(0), Some(0));
        assert_eq!(map.line_at(geo.rows - 1), Some(1_000));
        assert!(map.dots.iter().all(|row| row[0] != 0));

        let narrow = view.prepare(&doc, dimensions(28), &config);
        assert!(narrow.minimap_columns().is_empty());
        assert_eq!(narrow.scrollbar_columns(), 26..28);
        assert!(view.minimap(&doc, narrow, config.tab_size).is_none());
    }

    #[test]
    fn tab_wide_and_combining_graphemes_map_to_cells() {
        let line = Line::new("\t界a\u{301}z".into(), 5, 5, 4, None);
        assert_eq!(line.hit(0, 1), (5, 5));
        assert_eq!(line.hit(0, 3), (6, 5));
        assert_eq!(line.hit(0, 4), (6, 6));
        assert_eq!(line.hit(0, 5), (7, 6));
        assert_eq!(line.hit(0, 6), (7, 7));
        assert_eq!(line.hit(0, 7), (9, 9));
        assert_eq!(line.caret(9), (0, 7));
    }

    #[test]
    fn wrap_prefers_word_boundaries_and_maps_the_second_row() {
        let doc = Document::new(Rope::from_str("hello world!!\nnext"), false, false);
        let config = Config::default();
        let geometry = Geometry::new(8, 10, 2, false, false, true);
        let mut view = View::default();
        view.prepare(&doc, geometry, &config);
        assert_eq!(view.line(&doc, 0).parts(), 2);
        assert_eq!(
            view.hit(&doc, geometry, 1, 2),
            (Row { line: 0, part: 1 }, 7, 7)
        );
        assert_eq!(view.hit(&doc, geometry, 0, 3).1, 14);
    }

    #[test]
    fn indexed_long_lines_match_a_scan_from_the_start() {
        let text = "ée\u{301}\t👩‍💻🇩🇪界a b,فارسی\u{200d}x".repeat(1_200);
        let chars = text.chars().count();
        let line = Line::new(text.clone(), 7, chars, 4, None);
        assert!(line.index().is_some_and(|index| index.len() > 10));
        let glyphs: Vec<_> = line
            .glyphs(0)
            .map(|glyph| (glyph.chars.clone(), glyph.x, glyph.width))
            .collect();
        for (number, (range, x, width)) in glyphs.iter().enumerate().step_by(41) {
            assert_eq!(line.caret(range.start), (0, *x), "caret at {}", range.start);
            assert_eq!(line.graphemes_before(range.start), Some(number));
            let first = line
                .glyphs_from(0, *x)
                .find(|glyph| glyph.x + glyph.width > *x)
                .unwrap();
            assert_eq!(first.chars, *range);
            let middle = x + width / 2;
            let expected = &glyphs[glyphs.partition_point(|(_, x, width)| x + width <= middle)];
            assert_eq!(line.hit(0, middle).1, expected.0.start);
        }
        let end = 7 + chars;
        assert_eq!(
            line.caret(end).1,
            glyphs.last().map(|(_, x, w)| x + w).unwrap()
        );
        assert_eq!(line.hit(0, usize::MAX - 1), (end, end));

        let doc = Document::new(Rope::from_str(&text), false, false);
        let mut view = View::default();
        let config = Config {
            word_wrap: false,
            ..Config::default()
        };
        view.prepare(&doc, Geometry::new(80, 20, 1, false, false, false), &config);
        let mut doc = doc;
        doc.goto(1, 9_001);
        assert_eq!(view.column(&doc), doc.column());

        let wrapped = Config::default();
        view.prepare(
            &doc,
            Geometry::new(80, 20, 1, false, false, false),
            &wrapped,
        );
        assert!(view.line(&doc, 0).parts() > 100);
        for column in [1, 2, 77, 78, 79, 500, 9_001, 20_000] {
            doc.goto(1, column);
            assert_eq!(view.column(&doc), doc.column(), "column {column}");
        }
    }

    #[test]
    fn narrow_wrap_makes_progress_with_tabs_and_wide_cells() {
        let line = Line::new("\t界".into(), 0, 2, 4, Some(1));
        assert_eq!(line.parts(), 3);
        assert_eq!(line.caret(2), (2, 0));
        assert_eq!(line.glyphs(1).next().unwrap().text, "�");
    }
}
