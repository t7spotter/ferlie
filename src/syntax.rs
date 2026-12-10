use crate::{config::Theme, document::Document};
use ratatui::style::Color;
use std::{collections::HashMap, ops::Range, path::Path, sync::OnceLock};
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
    state: Option<(usize, ParseState, HighlightState)>,
    cache: HashMap<usize, Spans>,
    checkpoints: std::collections::BTreeMap<usize, (ParseState, HighlightState)>,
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
            self.cache.clear();
            self.checkpoints.clear();
            self.state = None;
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
        let first = top.saturating_sub(96);
        let checkpoint = self.checkpoints.range(first..=top).next_back();
        let fallback = || {
            checkpoint.map_or_else(
                || {
                    (
                        first,
                        ParseState::new(&syntaxes.syntaxes()[id]),
                        HighlightState::new(&highlighter, Default::default()),
                    )
                },
                |(&line, (parser, state))| (line, parser.clone(), state.clone()),
            )
        };
        let (start, mut parser, mut state) = self
            .state
            .take()
            .filter(|(next, _, _)| (first..=top).contains(next))
            .unwrap_or_else(fallback);
        let foreground = theme.settings.foreground;
        for line in start..=bottom {
            if line % 64 == 0 && self.checkpoints.len() < 128 {
                self.checkpoints
                    .insert(line, (parser.clone(), state.clone()));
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
                                spans.push((range, Color::Rgb(color.r, color.g, color.b)));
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
        self.state = Some((bottom + 1, parser, state));
    }

    pub fn line(&self, line: usize) -> &[(Range<usize>, Color)] {
        self.cache.get(&line).map_or(&[], Vec::as_slice)
    }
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
