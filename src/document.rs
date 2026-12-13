use ropey::Rope;
use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete, UnicodeSegmentation};

pub const MAX_TEXT_BYTES: usize = 128 * 1024 * 1024;
const HISTORY_BYTES: usize = 32 * 1024 * 1024;

/// Whether the bytes hold control characters that mark binary data: 0–8, 14–26,
/// 28–31, and 127. The branch-free range comparisons let the compiler check many
/// bytes at once in large files.
pub fn has_binary_control(bytes: &[u8]) -> bool {
    bytes.chunks(4096).any(|chunk| {
        chunk.iter().fold(0_u8, |found, &byte| {
            found
                | u8::from(byte < 9)
                | u8::from(byte.wrapping_sub(14) < 13)
                | u8::from(byte.wrapping_sub(28) < 4)
                | u8::from(byte == 127)
        }) != 0
    })
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub cursor: usize,
    pub anchor: Option<usize>,
}

impl Selection {
    pub fn range(self) -> Range<usize> {
        let anchor = self.anchor.unwrap_or(self.cursor);
        anchor.min(self.cursor)..anchor.max(self.cursor)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Typing,
    Backspace,
    Delete,
    Atomic,
}

#[derive(Clone)]
struct State {
    text: Rope,
    selection: Selection,
    revision: u64,
}

/// A history entry: the state to restore, its byte cost, and the first line it changes.
type Snapshot = (State, usize, usize);

pub struct Document {
    state: State,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    /// Recent text changes as (from revision, to revision, first changed line).
    changes: VecDeque<(u64, u64, usize)>,
    undo_cost: usize,
    saved: u64,
    /// The text as last opened or saved. It shares unchanged rope nodes with history.
    saved_text: Rope,
    sequence: u64,
    group: Option<(Edit, Instant)>,
    pub crlf: bool,
    pub bom: bool,
}

impl Document {
    pub fn new(text: Rope, crlf: bool, bom: bool) -> Self {
        Self {
            saved_text: text.clone(),
            state: State {
                text,
                selection: Selection::default(),
                revision: 0,
            },
            undo: VecDeque::new(),
            redo: Vec::new(),
            changes: VecDeque::new(),
            undo_cost: 0,
            saved: 0,
            sequence: 0,
            group: None,
            crlf,
            bom,
        }
    }

    pub fn text(&self) -> &Rope {
        &self.state.text
    }
    pub fn selection(&self) -> Selection {
        self.state.selection
    }
    pub fn cursor(&self) -> usize {
        self.selection().cursor
    }
    pub fn revision(&self) -> u64 {
        self.state.revision
    }
    pub fn pristine(&self) -> bool {
        self.text().len_chars() == 0
            && !self.dirty()
            && self.undo.is_empty()
            && self.redo.is_empty()
    }

    pub fn dirty(&self) -> bool {
        self.saved != self.revision()
    }

    /// The first line that may differ from `revision`, if recent history covers it.
    pub fn changed_line_since(&self, revision: u64) -> Option<usize> {
        let mut current = self.revision();
        let mut first = usize::MAX;
        for &(from, to, line) in self.changes.iter().rev() {
            if current == revision {
                break;
            }
            if to != current {
                return None;
            }
            first = first.min(line);
            current = from;
        }
        (current == revision).then_some(first)
    }

    fn record_change(&mut self, from: u64, line: usize) {
        if self.changes.len() == 64 {
            self.changes.pop_front();
        }
        self.changes.push_back((from, self.revision(), line));
    }

    pub fn saved_text(&self) -> &Rope {
        &self.saved_text
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.revision();
        self.saved_text = self.text().clone();
        self.group = None;
    }

    pub fn select(&mut self, selection: Selection) {
        self.state.selection = selection;
        self.group = None;
    }

    pub fn move_to(&mut self, cursor: usize, extend: bool) {
        let before = self.selection();
        self.select(Selection {
            cursor,
            anchor: extend.then_some(before.anchor.unwrap_or(before.cursor)),
        });
    }

    pub fn line(&self, position: usize) -> usize {
        self.text().char_to_line(position)
    }

    pub fn line_range(&self, line: usize) -> Range<usize> {
        let text = self.text();
        let start = text.line_to_char(line);
        let mut end = text.line_to_char(line + 1);
        if end > start && text.char(end - 1) == '\n' {
            end -= 1;
            if end > start && text.char(end - 1) == '\r' {
                end -= 1;
            }
        }
        start..end
    }

    pub fn goto(&mut self, line: usize, column: usize) {
        let line = line.saturating_sub(1).min(self.text().len_lines() - 1);
        let range = self.line_range(line);
        let position = (0..column.saturating_sub(1))
            .try_fold(range.start, |pos, _| {
                (pos < range.end).then(|| self.step(pos, true))
            })
            .unwrap_or(range.end);
        self.move_to(position, false);
    }

    pub fn column(&self) -> usize {
        let cursor = self.cursor();
        let start = self.text().line_to_char(self.line(cursor));
        let prefix = self.text().slice(start..cursor);
        if prefix.len_bytes() == prefix.len_chars()
            && !prefix.chunks().any(|chunk| chunk.contains("\r\n"))
        {
            return prefix.len_chars() + 1;
        }
        prefix.as_str().map_or_else(
            || prefix.to_string().graphemes(true).count(),
            |text| text.graphemes(true).count(),
        ) + 1
    }

    pub fn step(&self, position: usize, forward: bool) -> usize {
        let text = self.text();
        let byte = text.char_to_byte(position);
        let mut cursor = GraphemeCursor::new(byte, text.len_bytes(), true);
        let chunk_at = if forward {
            byte
        } else {
            byte.saturating_sub(1)
        };
        let (mut chunk, mut start, _, _) = text.chunk_at_byte(chunk_at);
        loop {
            let result = if forward {
                cursor.next_boundary(chunk, start)
            } else {
                cursor.prev_boundary(chunk, start)
            };
            match result {
                Ok(Some(byte)) => return text.byte_to_char(byte),
                Ok(None) => return position,
                Err(GraphemeIncomplete::NextChunk) => {
                    (chunk, start, _, _) = text.chunk_at_byte(start + chunk.len());
                }
                Err(GraphemeIncomplete::PrevChunk) => {
                    (chunk, start, _, _) = text.chunk_at_byte(start - 1);
                }
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context, context_start, _, _) = text.chunk_at_byte(end - 1);
                    cursor.provide_context(&context[..end - context_start], context_start);
                }
                Err(GraphemeIncomplete::InvalidOffset) => unreachable!("rope chunk covers cursor"),
            }
        }
    }

    pub fn word_step(&self, position: usize, forward: bool) -> usize {
        let text = self.text();
        let mut p = position;
        let category = |p: usize| char_kind(text.char(p));
        if forward {
            if p < text.len_chars() && category(p) != 0 {
                let kind = category(p);
                while p < text.len_chars() && category(p) == kind {
                    p = self.step(p, true);
                }
            }
            while p < text.len_chars() && category(p) == 0 {
                p = self.step(p, true);
            }
        } else {
            while p > 0 && category(self.step(p, false)) == 0 {
                p = self.step(p, false);
            }
            if p > 0 {
                let kind = category(self.step(p, false));
                while p > 0 && category(self.step(p, false)) == kind {
                    p = self.step(p, false);
                }
            }
        }
        p
    }

    pub fn word_at(&self, pos: usize) -> Range<usize> {
        let line = self.line_range(self.line(pos));
        let pos = pos.min(line.end);
        if pos == line.end {
            return pos..pos;
        }
        let kind = char_kind(self.text().char(pos));
        let mut start = pos;
        let mut end = self.step(pos, true).min(line.end);
        while start > line.start {
            let before = self.step(start, false);
            if char_kind(self.text().char(before)) != kind {
                break;
            }
            start = before;
        }
        while end < line.end && char_kind(self.text().char(end)) == kind {
            end = self.step(end, true);
        }
        start..end
    }

    pub fn fits(&self, range: Range<usize>, bytes: usize) -> bool {
        let bom_bytes = if self.bom { 3 } else { 0 };
        let remainder = self.text().len_bytes() - self.text().slice(range).len_bytes();
        bytes <= MAX_TEXT_BYTES - bom_bytes - remainder
    }

    pub fn replace(&mut self, range: Range<usize>, value: &str, action: Edit) -> bool {
        if range.is_empty() && value.is_empty() {
            return false;
        }
        let now = Instant::now();
        let group = action != Edit::Atomic && self.selection().range().is_empty();
        let merge = group
            && self.group.is_some_and(|(previous, time)| {
                previous == action && now.duration_since(time) < Duration::from_millis(750)
            });
        let cost = self.text().slice(range.clone()).len_bytes() + value.len();
        let line = self.text().char_to_line(range.start);
        let from = self.revision();
        if merge {
            if let Some((_, previous_cost, first)) = self.undo.back_mut() {
                *previous_cost += cost;
                *first = (*first).min(line);
            }
        } else {
            self.undo.push_back((self.state.clone(), cost, line));
        }
        self.undo_cost += cost;
        while self.undo.len() > 1 && (self.undo.len() > 128 || self.undo_cost > HISTORY_BYTES) {
            if let Some((_, cost, _)) = self.undo.pop_front() {
                self.undo_cost -= cost;
            }
        }
        self.redo.clear();
        let start = range.start;
        self.state.text.remove(range);
        self.state.text.insert(start, value);
        let end = start + value.chars().count();
        let cursor = if self.state.text.get_char(end) == Some('\n')
            && end > 0
            && self.state.text.char(end - 1) == '\r'
        {
            end + 1
        } else {
            end
        };
        // Joining lines or inserting a combining character can merge graphemes
        // across the edit boundary. Leave the caret on a valid boundary.
        let previous = self.step(cursor, false);
        let boundary = if previous == cursor {
            cursor
        } else {
            self.step(previous, true)
        };
        self.state.selection = Selection {
            cursor: cursor.max(boundary),
            anchor: None,
        };
        self.sequence += 1;
        self.state.revision = self.sequence;
        self.record_change(from, line);
        self.group = group.then_some((action, now));
        true
    }

    pub fn insert(&mut self, value: &str, action: Edit) -> bool {
        let range = self.selection().range();
        self.replace(range, value, action)
    }

    pub fn delete(&mut self, forward: bool) -> bool {
        let mut range = self.selection().range();
        if range.is_empty() {
            let target = self.step(range.start, forward);
            if forward {
                range.end = target;
            } else {
                range.start = target;
            }
        }
        self.replace(
            range,
            "",
            if forward {
                Edit::Delete
            } else {
                Edit::Backspace
            },
        )
    }

    pub fn undo(&mut self) -> bool {
        self.group = None;
        if let Some((state, cost, line)) = self.undo.pop_back() {
            let from = self.revision();
            self.undo_cost -= cost;
            self.redo
                .push((std::mem::replace(&mut self.state, state), cost, line));
            self.record_change(from, line);
            return true;
        }
        false
    }

    pub fn redo(&mut self) -> bool {
        self.group = None;
        if let Some((state, cost, line)) = self.redo.pop() {
            let from = self.revision();
            self.undo_cost += cost;
            self.undo
                .push_back((std::mem::replace(&mut self.state, state), cost, line));
            self.record_change(from, line);
            return true;
        }
        false
    }

    pub fn newline(&self) -> &'static str {
        if self.crlf {
            "\r\n"
        } else {
            "\n"
        }
    }

    pub fn paste_text<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        if !text.contains('\r') && (!self.crlf || !text.contains('\n')) {
            return text.into();
        }
        let mut output = String::with_capacity(text.len());
        let mut text = text.chars().peekable();
        while let Some(ch) = text.next() {
            if ch == '\r' || ch == '\n' {
                if ch == '\r' && text.peek() == Some(&'\n') {
                    text.next();
                }
                output.push_str(self.newline());
            } else {
                output.push(ch);
            }
        }
        output.into()
    }

    pub fn matching_brackets(&self) -> Option<(usize, usize)> {
        const LIMIT: usize = 32_768;
        let text = self.text();
        let cursor = self.cursor();
        let pairs = [('(', ')'), ('[', ']'), ('{', '}')];
        let (at, ch) = [Some(cursor), cursor.checked_sub(1)]
            .into_iter()
            .flatten()
            .filter_map(|p| text.get_char(p).map(|ch| (p, ch)))
            .find(|&(_, ch)| pairs.iter().any(|&(open, close)| ch == open || ch == close))?;
        let &(open, close) = pairs
            .iter()
            .find(|&&(open, close)| ch == open || ch == close)?;
        let mut depth = 1;
        let mut iter = text.chars_at(if ch == open { at + 1 } else { at });
        if ch == close {
            iter.reverse();
        }
        for (offset, candidate) in iter.take(LIMIT).enumerate() {
            if candidate == ch {
                depth += 1;
            }
            if candidate == if ch == open { close } else { open } {
                depth -= 1;
            }
            if depth == 0 {
                return Some((
                    at,
                    if ch == open {
                        at + offset + 1
                    } else {
                        at - offset - 1
                    },
                ));
            }
        }
        None
    }
}

fn char_kind(ch: char) -> u8 {
    if ch.is_whitespace() {
        0
    } else if ch.is_alphanumeric() || ch == '_' {
        1
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn document(text: &str) -> Document {
        Document::new(Rope::from_str(text), true, false)
    }

    #[test]
    fn selections_and_history_restore_both_text_and_caret() {
        let mut doc = document("one\r\ntwo");
        doc.move_to(1, false);
        doc.move_to(6, true);
        assert!(doc.insert("X", Edit::Typing));
        assert_eq!(doc.text().to_string(), "oXwo");
        assert!(doc.undo());
        assert_eq!(doc.selection().range(), 1..6);
        assert!(!doc.dirty());
        assert!(doc.redo());
        doc.mark_saved();
        doc.delete(false);
        assert_eq!(doc.text().to_string(), "owo");
        assert!(doc.undo());
        assert!(!doc.dirty());
    }

    #[test]
    fn joined_graphemes_and_crlf_use_single_caret_step() {
        let mut doc = document("a\u{301}👩‍💻\r\n界");
        assert_eq!(doc.step(0, true), 2);
        assert_eq!(doc.step(2, true), 5);
        assert_eq!(doc.step(5, true), 7);
        assert_eq!(doc.step(7, false), 5);
        doc.goto(1, 3);
        assert_eq!(doc.cursor(), 5);
        assert_eq!(doc.column(), 3);
        doc.delete(true);
        assert_eq!(doc.text().to_string(), "a\u{301}👩‍💻界");
    }

    #[test]
    fn boundaries_work_across_rope_chunks() {
        let value = format!("{}{}b", "a".repeat(1033), "\u{301}".repeat(2048));
        let doc = document(&value);
        assert_eq!(doc.step(1032, true), 3081);
        assert_eq!(doc.step(3081, false), 1032);
    }

    #[test]
    fn cursor_matches_unicode_boundaries_over_many_rope_chunks() {
        let text = "a\u{301}👩‍💻🇩🇪🇨🇦🇲🇦한\r\nक्‍ष\t界".repeat(256);
        let doc = document(&text);
        let mut start = 0;
        for grapheme in text.graphemes(true) {
            let end = start + grapheme.chars().count();
            assert_eq!(doc.step(start, true), end, "forward at {start}");
            assert_eq!(doc.step(end, false), start, "backward at {end}");
            start = end;
        }
    }

    #[test]
    fn change_log_reports_the_first_changed_line() {
        let mut doc = document("a\nb\nc\nd\n");
        let start = doc.revision();
        doc.goto(3, 1);
        doc.insert("x", Edit::Typing);
        let typed = doc.revision();
        assert_eq!(doc.changed_line_since(start), Some(2));
        assert_eq!(doc.changed_line_since(typed), Some(usize::MAX));
        doc.goto(2, 2);
        doc.delete(true);
        assert_eq!(doc.changed_line_since(typed), Some(1));
        assert_eq!(doc.changed_line_since(start), Some(1));
        let joined = doc.revision();
        doc.undo();
        assert_eq!(doc.changed_line_since(joined), Some(1));
        assert_eq!(doc.changed_line_since(start), Some(1));
        assert_eq!(doc.changed_line_since(9_999), None);
        for _ in 0..80 {
            doc.insert("y", Edit::Atomic);
        }
        assert_eq!(doc.changed_line_since(start), None);
    }

    #[test]
    fn binary_control_bytes_are_found_anywhere() {
        for byte in 0..=u8::MAX {
            let expected = matches!(byte, 0..=8 | 14..=26 | 28..=31 | 127);
            assert_eq!(has_binary_control(&[b'a', byte]), expected, "{byte}");
        }
        let mut bytes = "text\twith\r\nlines\x1b[0m".repeat(2_000).into_bytes();
        assert!(!has_binary_control(&bytes));
        for (position, byte) in [(0, 0), (4095, 8), (4096, 127), (bytes.len() - 1, 31)] {
            let original = bytes[position];
            bytes[position] = byte;
            assert!(has_binary_control(&bytes), "{byte} at {position}");
            bytes[position] = original;
        }
    }

    #[test]
    fn grouped_typing_and_paste_normalization() {
        let mut doc = document("");
        doc.insert("a", Edit::Typing);
        doc.insert("b", Edit::Typing);
        doc.insert("c", Edit::Typing);
        doc.undo();
        assert_eq!(doc.text().to_string(), "");
        doc.redo();
        assert_eq!(doc.text().to_string(), "abc");
        assert_eq!(doc.paste_text("x\ny\r\nz\r"), "x\r\ny\r\nz\r\n");
    }
}
