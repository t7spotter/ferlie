use crate::document::Document;
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

pub const MINIMAP_COLUMNS: usize = 12;
const LINES_PER_CELL: usize = 4;
const TEXT_CELLS_PER_DOT: usize = 4;
const DOTS: [[u8; 2]; LINES_PER_CELL] = [[1, 8], [2, 16], [4, 32], [64, 128]];

pub struct Minimap {
    pub(super) key: (u64, usize, usize),
    lines: usize,
    pub dots: Vec<[u8; MINIMAP_COLUMNS]>,
}

impl Minimap {
    pub(super) fn new(doc: &Document, key: (u64, usize, usize)) -> Self {
        let (_, height, tab) = key;
        let mut map = Self {
            key,
            lines: doc.text().len_lines(),
            dots: vec![[0; MINIMAP_COLUMNS]; height],
        };
        let preview_width = MINIMAP_COLUMNS * 2 * TEXT_CELLS_PER_DOT;
        for row in 0..height {
            let lines = map.lines_at(row);
            let samples = lines.len().min(LINES_PER_CELL);
            // Sample at most four logical lines per minimap row, regardless of file size.
            for (slot, dots) in DOTS.iter().take(samples).enumerate() {
                let line = lines.start + slot * lines.len() / samples;
                let mut column = 0;
                for ch in doc.text().line(line).chars().take(2 * preview_width) {
                    if matches!(ch, '\r' | '\n') {
                        break;
                    }
                    let width = if ch == '\t' {
                        tab - column % tab
                    } else {
                        ch.width().unwrap_or(1)
                    };
                    let end = (column + width).min(preview_width);
                    if !ch.is_whitespace() {
                        for cell in column..end {
                            let dot = cell / TEXT_CELLS_PER_DOT;
                            map.dots[row][dot / 2] |= dots[dot % 2];
                        }
                    }
                    column = end;
                    if column == preview_width {
                        break;
                    }
                }
            }
        }
        map
    }

    pub fn lines_at(&self, row: usize) -> Range<usize> {
        let height = self.dots.len().max(1);
        let row = row.min(height);
        if self.lines > height * LINES_PER_CELL {
            row * self.lines / height..(row + 1).min(height) * self.lines / height
        } else {
            (row * LINES_PER_CELL).min(self.lines)..((row + 1) * LINES_PER_CELL).min(self.lines)
        }
    }

    pub fn line_at(&self, row: usize) -> Option<usize> {
        let lines = self.lines_at(row);
        if lines.is_empty() {
            None
        } else if lines.start == 0 {
            Some(0)
        } else if lines.end == self.lines {
            Some(lines.end - 1)
        } else {
            Some(lines.start + lines.len() / 2)
        }
    }
}
