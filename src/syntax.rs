use crate::{config::Theme, document::Document};
use ratatui::style::Color;
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    path::Path,
    sync::OnceLock,
};
use syntect::{
    highlighting::{HighlightState, Highlighter, RangedHighlightIterator, ThemeSet},
    parsing::{ParseState, SyntaxSet},
};

const MAX_LINE_BYTES: usize = 8192;
static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();
static THEMES: OnceLock<ThemeSet> = OnceLock::new();

pub type Spans = Vec<(Range<usize>, Color)>;

#[derive(Default)]
pub struct Syntax {
    id: Option<usize>,
    ready: bool,
    cache: HashMap<usize, Spans>,
    /// Parser states at the start of lines: every 64th line and recently parsed lines.
    states: BTreeMap<usize, (ParseState, HighlightState)>,
    key: Option<(u64, bool)>,
}

impl Syntax {
    pub fn prepare(
        &mut self,
        document: &Document,
        path: Option<&Path>,
        top: usize,
        bottom: usize,
        theme: Theme,
    ) {
        if theme == Theme::Mono
            || path.is_none()
            || path
                .and_then(Path::extension)
                .is_some_and(|ext| ext == "txt")
        {
            return;
        }
        let light = theme == Theme::Light;
        let key = Some((document.revision(), light));
        if self.key != key {
            // An edit only affects its first changed line and the lines after it.
            let edited = self
                .key
                .filter(|&(_, was_light)| was_light == light)
                .and_then(|(revision, _)| document.changed_line_since(revision));
            if let Some(line) = edited {
                self.cache.retain(|&cached, _| cached < line);
                self.states.split_off(&line.saturating_add(1));
            } else {
                self.cache.clear();
                self.states.clear();
            }
            self.key = key;
        }
        if (top..=bottom).all(|line| self.cache.contains_key(&line)) {
            return;
        }
        if self.cache.len() > 512 {
            self.cache.retain(|&line, _| (top..=bottom).contains(&line));
        }
        let extension = path.and_then(Path::extension).and_then(|ext| ext.to_str());
        if matches!(extension, Some("toml" | "ini" | "conf" | "properties")) {
            for line in top..=bottom {
                self.cache.entry(line).or_insert_with(|| {
                    let slice = document.text().line(line);
                    if slice.len_bytes() > MAX_LINE_BYTES {
                        Vec::new()
                    } else {
                        config_spans(&slice.to_string(), light)
                    }
                });
            }
            return;
        }
        let syntaxes = SYNTAXES.get_or_init(SyntaxSet::load_defaults_newlines);
        if !self.ready {
            self.id = path
                .and_then(|path| path.file_name())
                .and_then(|name| name.to_str())
                .and_then(|name| {
                    let extension = Path::new(name).extension().and_then(|ext| ext.to_str());
                    syntaxes
                        .find_syntax_by_extension(name)
                        .or_else(|| {
                            extension.and_then(|ext| syntaxes.find_syntax_by_extension(ext))
                        })
                        .or_else(|| match name {
                            ".env" | ".gitignore" | "Containerfile" => {
                                syntaxes.find_syntax_by_extension("sh")
                            }
                            _ => None,
                        })
                        .or_else(|| {
                            // Shebangs and markers such as <?xml identify extensionless files.
                            let first = document.text().line(0);
                            let first: String = first.chars().take(256).collect();
                            syntaxes.find_syntax_by_first_line(&first)
                        })
                        .and_then(|syntax| {
                            syntaxes
                                .syntaxes()
                                .iter()
                                .position(|candidate| std::ptr::eq(candidate, syntax))
                        })
                });
            self.ready = true;
        }
        let Some(id) = self.id else {
            return;
        };
        let themes = THEMES.get_or_init(ThemeSet::load_defaults);
        let theme = &themes.themes[if light {
            "InspiredGitHub"
        } else {
            "base16-ocean.dark"
        }];
        let highlighter = Highlighter::new(theme);
        let missing = (top..=bottom)
            .find(|line| !self.cache.contains_key(line))
            .unwrap_or(top);
        let first = top.saturating_sub(96);
        let (start, mut parser, mut state) =
            self.states.range(first..=missing).next_back().map_or_else(
                || {
                    (
                        first,
                        ParseState::new(&syntaxes.syntaxes()[id]),
                        HighlightState::new(&highlighter, Default::default()),
                    )
                },
                |(&line, (parser, state))| (line, parser.clone(), state.clone()),
            );
        let foreground = theme.settings.foreground;
        for line in start..=bottom {
            if line % 64 == 0 || line >= top {
                self.states.insert(line, (parser.clone(), state.clone()));
            }
            let slice = document.text().line(line);
            let mut spans = Vec::new();
            if slice.len_bytes() <= MAX_LINE_BYTES {
                let text = slice.to_string();
                if let Ok(ops) = parser.parse_line(&text, syntaxes) {
                    if line >= top {
                        for (style, _, range) in
                            RangedHighlightIterator::new(&mut state, &ops, &text, &highlighter)
                        {
                            if Some(style.foreground) != foreground {
                                let color = style.foreground;
                                spans.push((
                                    range,
                                    ferlie_color((color.r, color.g, color.b), light),
                                ));
                            }
                        }
                    } else {
                        // Advance the highlight state through preceding lines.
                        RangedHighlightIterator::new(&mut state, &ops, &text, &highlighter)
                            .for_each(drop);
                    }
                }
            }
            if line >= top {
                self.cache.insert(line, spans);
            }
        }
        self.states.insert(bottom + 1, (parser, state));
        if self.states.len() > 1024 {
            // Keep the visible window and at most about a thousand checkpoints near it.
            let window = top..=bottom + 1;
            let near = top.saturating_sub(32_768)..=bottom + 32_768;
            self.states
                .retain(|line, _| window.contains(line) || (line % 64 == 0 && near.contains(line)));
        }
    }

    pub fn line(&self, line: usize) -> &[(Range<usize>, Color)] {
        self.cache.get(&line).map_or(&[], Vec::as_slice)
    }
}

/// Moves the bundled themes onto Ferlie's palette, the one `config_spans` uses.
/// Comments become readable on Ferlie's canvas, and base16's red, which reads as an
/// error, becomes the label color.
fn ferlie_color(rgb: (u8, u8, u8), light: bool) -> Color {
    let (r, g, b) = match (light, rgb) {
        (false, (0x65, 0x73, 0x7e)) => (143, 160, 181),
        (false, (0xbf, 0x61, 0x6a)) => (125, 196, 209),
        (false, (0xd0, 0x87, 0x70)) => (235, 174, 123),
        (true, (0x96, 0x98, 0x96)) => (85, 100, 111),
        (_, rgb) => rgb,
    };
    Color::Rgb(r, g, b)
}

pub fn config_spans(line: &str, light: bool) -> Spans {
    let (label, string, literal, comment) = if light {
        (
            Color::Rgb(22, 94, 103),
            Color::Rgb(40, 102, 54),
            Color::Rgb(130, 69, 35),
            Color::Rgb(85, 100, 111),
        )
    } else {
        (
            Color::Rgb(125, 196, 209),
            Color::Rgb(163, 190, 140),
            Color::Rgb(235, 174, 123),
            Color::Rgb(143, 160, 181),
        )
    };
    let body = line.trim_start();
    let offset = line.len() - body.len();
    let mut spans = Vec::new();
    if body.starts_with(['#', ';']) {
        spans.push((offset..line.len(), comment));
        return spans;
    }
    let label_end = if body.starts_with('[') {
        body.rfind(']').map_or(0, |end| end + 1)
    } else if let Some((name, _)) = body.split_once('=') {
        name.trim_end().len()
    } else {
        body.find(char::is_whitespace).unwrap_or(body.len())
    };
    if label_end > 0 {
        spans.push((offset..offset + label_end, label));
    }

    let mut tokens = line[offset + label_end..].char_indices().peekable();
    while let Some((start, ch)) = tokens.next() {
        let start = offset + label_end + start;
        if ch == '#' {
            spans.push((start..line.len(), comment));
            break;
        }
        if matches!(ch, '\'' | '"') {
            let mut end = line.len();
            while let Some((at, candidate)) = tokens.next() {
                if candidate == ch {
                    end = offset + label_end + at + candidate.len_utf8();
                    break;
                }
                if ch == '"' && candidate == '\\' {
                    tokens.next();
                }
            }
            spans.push((start..end, string));
        } else if ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-') {
            let mut end = start + ch.len_utf8();
            while tokens.peek().is_some_and(|(_, next)| {
                next.is_ascii_alphanumeric() || matches!(next, '.' | '_' | '+' | '-')
            }) {
                if let Some((_, next)) = tokens.next() {
                    end += next.len_utf8();
                }
            }
            let value = &line[start..end];
            if matches!(value, "true" | "false" | "on" | "off")
                || value.as_bytes().iter().any(u8::is_ascii_digit)
                    && matches!(value.as_bytes()[0], b'0'..=b'9' | b'+' | b'-')
            {
                spans.push((start..end, literal));
            }
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Edit;
    use ropey::Rope;

    #[test]
    fn toml_and_rust_receive_syntax_colors() {
        for (path, text) in [
            ("settings.toml", "workers = 4 # default\nname = \"a#b\"\n"),
            ("main.rs", "fn main() { let name = \"ferlie\"; }\n"),
        ] {
            let doc = Document::new(Rope::from_str(text), false, false);
            let mut syntax = Syntax::default();
            syntax.prepare(&doc, Some(Path::new(path)), 0, 0, Theme::Dark);
            assert!(syntax.line(0).len() >= 2, "{path}");
        }
    }

    fn scrolled(doc: &Document, until: usize) -> Syntax {
        let mut syntax = Syntax::default();
        for top in (0..=until).step_by(40) {
            syntax.prepare(doc, Some(Path::new("main.rs")), top, top + 39, Theme::Dark);
        }
        syntax
    }

    #[test]
    fn edits_keep_context_from_a_distant_block_comment() {
        let text = format!("/*\n{}*/\nfn main() {{}}\n", "let value = 1;\n".repeat(200));
        let mut doc = Document::new(Rope::from_str(&text), false, false);
        let mut syntax = scrolled(&doc, 120);
        let comment = syntax.line(1).to_vec();
        assert_eq!(comment.len(), 1);
        assert_eq!(syntax.line(150)[0].1, comment[0].1);
        doc.goto(151, 1);
        doc.insert("y", Edit::Typing);
        syntax.prepare(&doc, Some(Path::new("main.rs")), 120, 159, Theme::Dark);
        assert_eq!(syntax.line(150).len(), 1, "{:?}", syntax.line(150));
        assert_eq!(syntax.line(150)[0].1, comment[0].1);
    }

    #[test]
    fn incremental_highlighting_matches_a_full_parse() {
        let source = include_str!("syntax.rs").repeat(3);
        let mut doc = Document::new(Rope::from_str(&source), false, false);
        let mut syntax = scrolled(&doc, 200);
        let (top, bottom) = (200, 239);
        for (line, column, text) in [(210, 1, "\""), (205, 5, "x"), (230, 1, "\n// c\n")] {
            doc.goto(line, column);
            doc.insert(text, Edit::Atomic);
            syntax.prepare(&doc, Some(Path::new("main.rs")), top, bottom, Theme::Dark);
            let fresh = scrolled(&doc, 200);
            for row in top..=bottom {
                assert_eq!(
                    syntax.line(row),
                    fresh.line(row),
                    "line {row} after {text:?}"
                );
            }
        }
        doc.undo();
        syntax.prepare(&doc, Some(Path::new("main.rs")), top, bottom, Theme::Dark);
        let fresh = scrolled(&doc, 200);
        for row in top..=bottom {
            assert_eq!(syntax.line(row), fresh.line(row), "line {row} after undo");
        }
    }

    #[test]
    fn shebang_identifies_extensionless_scripts() {
        let doc = Document::new(
            Rope::from_str("#!/usr/bin/env python3\ndef main():\n    return \"x\"\n"),
            false,
            false,
        );
        let mut syntax = Syntax::default();
        syntax.prepare(&doc, Some(Path::new("deploy")), 0, 2, Theme::Dark);
        assert!(!syntax.line(1).is_empty());
        let plain = Document::new(Rope::from_str("just words\n"), false, false);
        let mut syntax = Syntax::default();
        syntax.prepare(&plain, Some(Path::new("README")), 0, 0, Theme::Dark);
        assert!(syntax.line(0).is_empty());
    }
}
