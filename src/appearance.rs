use crate::config::{Accent, Config, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Theme,
    Accent,
    LineNumbers,
    WordWrap,
    Syntax,
    HighlightLine,
    Mascot,
}

impl Setting {
    pub const ALL: [Self; 7] = [
        Self::Theme,
        Self::Accent,
        Self::LineNumbers,
        Self::WordWrap,
        Self::Syntax,
        Self::HighlightLine,
        Self::Mascot,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Accent => "Accent",
            Self::LineNumbers => "Line numbers",
            Self::WordWrap => "Word wrap",
            Self::Syntax => "Syntax colors",
            Self::HighlightLine => "Active line",
            Self::Mascot => "Mascot",
        }
    }

    pub fn value(self, config: &Config) -> &'static str {
        let on_off = |enabled| if enabled { "On" } else { "Off" };
        match self {
            Self::Theme => match config.theme {
                Theme::Dark => "Dark",
                Theme::Light => "Light",
                Theme::Mono => "Monochrome",
            },
            Self::Accent => match config.accent {
                Accent::Teal => "Teal",
                Accent::Blue => "Blue",
                Accent::Violet => "Violet",
                Accent::Amber => "Amber",
                Accent::Rose => "Rose",
            },
            Self::LineNumbers => on_off(config.line_numbers),
            Self::WordWrap => on_off(config.word_wrap),
            Self::Syntax => on_off(config.syntax),
            Self::HighlightLine => on_off(config.highlight_line),
            Self::Mascot => on_off(config.mascot),
        }
    }

    fn change(self, config: &mut Config, forward: bool) {
        match self {
            Self::Theme => {
                config.theme = cycle(
                    config.theme,
                    [Theme::Dark, Theme::Light, Theme::Mono],
                    forward,
                )
            }
            Self::Accent => {
                config.accent = cycle(
                    config.accent,
                    [
                        Accent::Teal,
                        Accent::Blue,
                        Accent::Violet,
                        Accent::Amber,
                        Accent::Rose,
                    ],
                    forward,
                )
            }
            Self::LineNumbers => config.line_numbers = !config.line_numbers,
            Self::WordWrap => config.word_wrap = !config.word_wrap,
            Self::Syntax => config.syntax = !config.syntax,
            Self::HighlightLine => config.highlight_line = !config.highlight_line,
            Self::Mascot => config.mascot = !config.mascot,
        }
    }
}

fn next(index: usize, total: usize, forward: bool) -> usize {
    (index + if forward { 1 } else { total - 1 }) % total
}

fn cycle<T: Copy + Eq, const N: usize>(value: T, values: [T; N], forward: bool) -> T {
    let index = values
        .iter()
        .position(|&item| item == value)
        .expect("available choice");
    values[next(index, N, forward)]
}

pub const BUTTONS: [&str; 3] = ["Apply", "Save as default", "Cancel"];
pub const FOCUS_COUNT: usize = Setting::ALL.len() + BUTTONS.len();

pub struct Editor {
    pub draft: Config,
    pub focus: usize,
    pub offset: usize,
    pub error: Option<String>,
}

impl Editor {
    pub fn new(config: &Config) -> Self {
        Self {
            draft: config.clone(),
            focus: 0,
            offset: 0,
            error: None,
        }
    }

    pub fn move_focus(&mut self, forward: bool) {
        self.focus = next(self.focus, FOCUS_COUNT, forward);
    }

    pub fn move_horizontal(&mut self, forward: bool) {
        if self.focus < Setting::ALL.len() {
            self.change(self.focus, forward);
        } else {
            self.focus =
                Setting::ALL.len() + next(self.focus - Setting::ALL.len(), BUTTONS.len(), forward);
        }
    }

    pub fn change(&mut self, index: usize, forward: bool) {
        Setting::ALL[index].change(&mut self.draft, forward);
        self.focus = index;
        self.error = None;
    }
}
