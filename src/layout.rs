use crate::{config::Config, document::Document};
use std::{collections::HashMap, ops::Range};
use unicode_linebreak::linebreaks;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const MAX_WRAP_BYTES: usize = 1024 * 1024;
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
        let header = if mascot && width >= 55 && height >= 10 {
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
        }
    }
    pub fn text_width(self) -> usize {
        self.width.saturating_sub(self.gutter).max(1)
    }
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
}

pub struct Line {
    pub text: String,
    segments: Vec<Segment>,
    start: usize,
    tab: usize,
    limit: usize,
    simple: bool,
}

impl Line {
    pub fn new(text: String, start: usize, chars: usize, tab: usize, wrap: Option<usize>) -> Self {
        let wrap = wrap.filter(|_| text.len() <= MAX_WRAP_BYTES);
        let simple = text.bytes().all(|byte| matches!(byte, b' '..=b'~'));
        let mut segments = Vec::new();
        if let Some(width) = wrap.filter(|&width| chars >= width.div_ceil(tab.max(2))) {
            let opportunities: Vec<_> = linebreaks(&text).map(|(byte, _)| byte).collect();
            let (mut byte, mut offset) = (0, start);
            while byte < text.len() {
                let (mut end_byte, mut end_char, mut x) = (byte, offset, 0);
                let mut last_break = None;
                let mut breaks = opportunities[opportunities.partition_point(|&b| b <= byte)..]
                    .iter()
                    .peekable();
                for grapheme in text[byte..].graphemes(true) {
                    let cells = glyph_width(grapheme, x, tab, width);
                    if x + cells > width {
                        if let Some((boundary, character)) = last_break {
                            end_byte = boundary;
                            end_char = character;
                        }
                        break;
                    }
                    x += cells;
                    end_byte += grapheme.len();
                    end_char += grapheme.chars().count();
                    while breaks.peek().is_some_and(|&&b| b <= end_byte) {
                        if breaks.next() == Some(&end_byte) {
                            last_break = Some((end_byte, end_char));
                        }
                    }
                }
                segments.push(Segment {
                    bytes: byte..end_byte,
                    chars: offset..end_char,
                });
                byte = end_byte;
                offset = end_char;
                if byte == text.len() && x == width {
                    segments.push(Segment {
                        bytes: byte..byte,
                        chars: offset..offset,
                    });
                }
            }
        }
        if segments.is_empty() {
            segments.push(Segment {
                bytes: 0..text.len(),
                chars: start..start + chars,
            });
        }
        Self {
            text,
            segments,
            start,
            tab,
            limit: wrap.unwrap_or(usize::MAX),
            simple,
        }
    }

    pub fn glyphs(&self, part: usize) -> impl Iterator<Item = Glyph<'_>> {
        self.glyphs_from(part, 0)
    }

    pub fn glyphs_from(&self, part: usize, left: usize) -> impl Iterator<Item = Glyph<'_>> {
        let segment = &self.segments[part];
        let skip = if self.simple {
            left.min(segment.bytes.len())
        } else {
            0
        };
        let (mut at, mut x) = (segment.chars.start + skip, skip);
        self.text[segment.bytes.start + skip..segment.bytes.end]
            .grapheme_indices(true)
            .map(move |(byte, value)| {
                let width = glyph_width(value, x, self.tab, self.limit);
                let end = at + value.chars().count();
                let text = display(value);
                let glyph = Glyph {
                    text: if text.width() > width { "�" } else { text },
                    chars: at..end,
                    byte: segment.bytes.start + skip + byte,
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

    fn caret(&self, cursor: usize) -> (usize, usize) {
        let part = self
            .segments
            .partition_point(|segment| segment.chars.start <= cursor)
            .saturating_sub(1);
        if self.simple {
            return (part, cursor - self.start(part));
        }
        let x = self
            .glyphs(part)
            .take_while(|glyph| glyph.chars.end <= cursor)
            .last()
            .map_or(0, |glyph| glyph.x + glyph.width);
        (part, x)
    }

    pub fn hit(&self, part: usize, x: usize) -> (usize, usize) {
        if self.simple {
            let at = self.start(part) + x.min(self.segments[part].chars.len());
            return (at, at);
        }
        for glyph in self.glyphs(part) {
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

#[derive(Default)]
pub struct View {
    pub top: Row,
    pub left: usize,
    pub preferred: Option<usize>,
    pub affinity: Option<Row>,
    cache_key: Option<(u64, usize, Option<usize>)>,
    lines: HashMap<usize, Line>,
}

impl View {
    pub fn prepare(&mut self, doc: &Document, geo: Geometry, conf: &Config) {
        let wrap = conf.word_wrap.then_some(geo.text_width());
        let key = Some((doc.revision(), conf.tab_size, wrap));
        if self.cache_key != key {
            self.lines.clear();
            self.cache_key = key;
        }
        self.top.line = self.top.line.min(doc.text().len_lines() - 1);
        let top = self.top;
        self.top.part = top.part.min(self.line(doc, top.line).parts() - 1);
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
                if row.part + 1 < self.line(doc, row.line).parts() {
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
                row.part = self.line(doc, row.line).parts() - 1;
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
    fn narrow_wrap_makes_progress_with_tabs_and_wide_cells() {
        let line = Line::new("\t界".into(), 0, 2, 4, Some(1));
        assert_eq!(line.parts(), 3);
        assert_eq!(line.caret(2), (2, 0));
        assert_eq!(line.glyphs(1).next().unwrap().text, "�");
    }
}
