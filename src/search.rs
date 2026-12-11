use crate::document::Document;
use std::ops::Range;

#[derive(Default)]
pub struct Search {
    pub text: String,
    revision: Option<u64>,
}

impl Search {
    pub fn prepare(&mut self, doc: &Document) {
        if self.revision != Some(doc.revision()) {
            self.text = doc.text().to_string();
            self.revision = Some(doc.revision());
        }
    }

    pub fn next(&self, query: &str, from: usize, backward: bool) -> Option<Range<usize>> {
        if query.is_empty() {
            return None;
        }
        let found = if backward {
            self.text[..from]
                .rfind(query)
                .or_else(|| self.text.rfind(query))
        } else {
            self.text[from..]
                .find(query)
                .map(|p| from + p)
                .or_else(|| self.text.find(query))
        }?;
        Some(found..found + query.len())
    }

    /// "3 of 41" for the match starting at `start`. Very large documents skip the
    /// count so typing in Find stays responsive.
    pub fn position(&self, query: &str, start: usize) -> Option<String> {
        const COUNT_LIMIT_BYTES: usize = 16 * 1024 * 1024;
        if query.is_empty() || self.text.len() > COUNT_LIMIT_BYTES {
            return None;
        }
        let (mut index, mut total) = (0, 0);
        for (offset, _) in self.text.match_indices(query) {
            total += 1;
            if offset <= start {
                index = total;
            }
        }
        (total > 0).then(|| format!("{index} of {total}"))
    }

    pub fn visible(&self, query: &str, visible: Range<usize>) -> Vec<Range<usize>> {
        if query.is_empty() || visible.is_empty() || query.len() > self.text.len() {
            return Vec::new();
        }
        let mut start = visible.start.saturating_sub(query.len() - 1);
        let mut end = (visible.end + query.len() - 1).min(self.text.len());
        while !self.text.is_char_boundary(start) {
            start -= 1;
        }
        while !self.text.is_char_boundary(end) {
            end += 1;
        }
        self.text[start..end]
            .match_indices(query)
            .map(|(p, _)| start + p..start + p + query.len())
            .filter(|range| range.end > visible.start && range.start < visible.end)
            .collect()
    }
}
