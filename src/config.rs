use serde::Deserialize;
use std::{env, fs, path::PathBuf};

pub const COMMAND: &str = env!("CARGO_PKG_NAME");

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    Mono,
}

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub theme: Theme,
    pub tab_size: usize,
    pub line_numbers: bool,
    pub word_wrap: bool,
    pub auto_indent: bool,
    pub mouse: bool,
    pub syntax: bool,
    pub spaces: bool,
    pub osc52: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            tab_size: 4,
            line_numbers: true,
            word_wrap: true,
            auto_indent: true,
            mouse: true,
            syntax: true,
            spaces: false,
            osc52: false,
        }
    }
}

fn home() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

pub fn path() -> Option<PathBuf> {
    let xdg = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let base = xdg.or_else(|| {
        home().map(|p| {
            if cfg!(target_os = "macos") {
                p.join("Library/Application Support")
            } else {
                p.join(".config")
            }
        })
    })?;
    Some(base.join(COMMAND).join("config.toml"))
}

pub fn recovery_dir() -> Option<PathBuf> {
    let xdg = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    let base = xdg.or_else(|| {
        home().map(|p| {
            if cfg!(target_os = "macos") {
                p.join("Library/Application Support")
            } else {
                p.join(".local/state")
            }
        })
    })?;
    Some(base.join(COMMAND).join("recovery"))
}

impl Config {
    pub fn load() -> (Self, Option<String>) {
        let result = path().map(|path| {
            match fs::read_to_string(&path) {
                Ok(source) => toml::from_str::<Self>(&source)
                    .map(Some)
                    .map_err(|error| error.to_string()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.to_string()),
            }
            .map_err(|error| format!("{} · {error}", path.display()))
        });
        let (mut config, warning) = match result {
            Some(Ok(Some(config))) => (config, None),
            Some(Err(error)) => (Self::default(), Some(format!("Using defaults · {error}"))),
            _ => (Self::default(), None),
        };
        let warning = if !(1..=16).contains(&config.tab_size) {
            config.tab_size = Self::default().tab_size;
            Some("Tab size must be 1–16 · using 4".to_owned())
        } else {
            warning
        };
        if env::var_os("NO_COLOR").is_some() || env::var_os("TERM").is_some_and(|s| s == "dumb") {
            config.theme = Theme::Mono;
        }
        (config, warning)
    }
}
