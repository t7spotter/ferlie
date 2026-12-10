use crate::{disk, document::Edit};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    env, fs, io,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub const COMMAND: &str = env!("CARGO_PKG_NAME");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    Mono,
}

impl Theme {
    pub fn forced_monochrome() -> Option<&'static str> {
        if env::var_os("NO_COLOR").is_some() {
            Some("NO_COLOR is set · preview is monochrome")
        } else if env::var_os("TERM").is_some_and(|term| term == "dumb") {
            Some("Terminal uses monochrome")
        } else {
            None
        }
    }

    pub fn effective(self) -> Self {
        if Self::forced_monochrome().is_some() {
            Self::Mono
        } else {
            self
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Teal,
    Blue,
    Violet,
    Amber,
    Rose,
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: Theme,
    pub accent: Accent,
    pub highlight_line: bool,
    pub mascot: bool,
    pub minimap: bool,
    pub tab_size: usize,
    pub line_numbers: bool,
    pub word_wrap: bool,
    pub auto_indent: bool,
    pub mouse: bool,
    pub syntax: bool,
    pub spaces: bool,
    pub osc52: bool,
    pub update_check: bool,
}

/// Settings this version understands. Others are reported and ignored, so a newer
/// configuration file still loads.
const KNOWN_SETTINGS: [&str; 14] = [
    "theme",
    "accent",
    "highlight_line",
    "mascot",
    "minimap",
    "tab_size",
    "line_numbers",
    "word_wrap",
    "auto_indent",
    "mouse",
    "syntax",
    "spaces",
    "osc52",
    "update_check",
];

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            accent: Accent::Teal,
            highlight_line: true,
            mascot: true,
            minimap: false,
            tab_size: 4,
            line_numbers: true,
            word_wrap: true,
            auto_indent: true,
            mouse: true,
            syntax: true,
            spaces: false,
            osc52: false,
            update_check: true,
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
    state_dir().map(|state| state.join("recovery"))
}

pub fn state_dir() -> Option<PathBuf> {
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
    Some(base.join(COMMAND))
}

/// Creates a directory for Ferlie's own files, readable only by the user. Existing
/// directories keep their permissions.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

impl Config {
    pub fn load() -> (Self, Option<String>) {
        let result = path().map(|path| {
            match fs::read_to_string(&path) {
                Ok(source) => Self::parse(source.trim_start_matches('\u{feff}')).map(Some),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(error.to_string()),
            }
            .map_err(|error| format!("{} · {error}", path.display()))
        });
        let (mut config, warning) = match result {
            Some(Ok(Some((config, unknown)))) => (config, unknown),
            Some(Err(error)) => (Self::default(), Some(format!("Using defaults · {error}"))),
            _ => (Self::default(), None),
        };
        let warning = if !(1..=16).contains(&config.tab_size) {
            config.tab_size = Self::default().tab_size;
            Some("Tab size must be 1–16 · using 4".to_owned())
        } else {
            warning
        };
        (config, warning)
    }

    fn parse(source: &str) -> Result<(Self, Option<String>), String> {
        let config = toml::from_str::<Self>(source).map_err(|error| error.to_string())?;
        let table = toml::from_str::<toml::Table>(source).map_err(|error| error.to_string())?;
        let unknown: Vec<_> = table
            .keys()
            .filter(|key| !KNOWN_SETTINGS.contains(&key.as_str()))
            .map(String::as_str)
            .collect();
        let warning = (!unknown.is_empty())
            .then(|| format!("Ignored unknown settings: {}", unknown.join(", ")));
        Ok((config, warning))
    }

    pub fn apply_appearance(&mut self, draft: &Self) {
        self.theme = draft.theme;
        self.accent = draft.accent;
        self.highlight_line = draft.highlight_line;
        self.mascot = draft.mascot;
        self.line_numbers = draft.line_numbers;
        self.word_wrap = draft.word_wrap;
        self.syntax = draft.syntax;
    }

    pub fn save_appearance(&self) -> io::Result<Option<String>> {
        let path = path().ok_or_else(|| io::Error::other("No config directory is available."))?;
        self.save_appearance_to(&path)
    }

    fn save_appearance_to(&self, path: &Path) -> io::Result<Option<String>> {
        if let Some(directory) = path.parent() {
            create_private_dir(directory)?;
        }
        // A configuration file that Ferlie creates stays private. Later saves keep its mode.
        let created = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path);
        if let Err(error) = created {
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
        let (mut doc, mut location) = disk::open(path)?;
        // Check writability even when the requested values match the current file.
        if location.read_only {
            return Err(io::Error::other("config.toml is read-only or hard-linked."));
        }
        let source = doc.text().to_string();
        let updated = self.update_appearance_toml(&source, doc.newline())?;
        if source != updated {
            let range = 0..doc.text().len_chars();
            if !doc.fits(range.clone(), updated.len()) {
                return Err(io::Error::other(
                    "Appearance settings exceed the file size limit.",
                ));
            }
            doc.replace(range, &updated, Edit::Atomic);
        }
        match disk::save(&mut doc, &mut location)? {
            disk::Save::Written { warning } => Ok(warning),
            disk::Save::Unchanged => Ok(None),
        }
    }

    fn update_appearance_toml(&self, source: &str, newline: &str) -> io::Result<String> {
        let invalid = |_| io::Error::other("Fix the invalid settings in config.toml and retry.");
        let existing: Self = toml::from_str(source).map_err(invalid)?;
        let values = toml::from_str::<BTreeMap<String, toml::Spanned<toml::Value>>>(source)
            .map_err(invalid)?;
        let theme = |value| match value {
            Theme::Dark => "\"dark\"",
            Theme::Light => "\"light\"",
            Theme::Mono => "\"mono\"",
        };
        let accent = |value| match value {
            Accent::Teal => "\"teal\"",
            Accent::Blue => "\"blue\"",
            Accent::Violet => "\"violet\"",
            Accent::Amber => "\"amber\"",
            Accent::Rose => "\"rose\"",
        };
        let boolean = |value| if value { "true" } else { "false" };
        let settings = [
            ("theme", theme(self.theme), theme(existing.theme)),
            ("accent", accent(self.accent), accent(existing.accent)),
            (
                "line_numbers",
                boolean(self.line_numbers),
                boolean(existing.line_numbers),
            ),
            (
                "word_wrap",
                boolean(self.word_wrap),
                boolean(existing.word_wrap),
            ),
            ("syntax", boolean(self.syntax), boolean(existing.syntax)),
            (
                "highlight_line",
                boolean(self.highlight_line),
                boolean(existing.highlight_line),
            ),
            ("mascot", boolean(self.mascot), boolean(existing.mascot)),
        ];
        let mut updated = source.to_owned();
        let mut replacements = Vec::new();
        for (key, value, old) in settings {
            if let Some(entry) = values.get(key) {
                if value != old {
                    replacements.push((entry.span(), value));
                }
            } else {
                if !updated.is_empty() && !updated.ends_with('\n') {
                    updated.push_str(newline);
                }
                updated.push_str(&format!("{key} = {value}{newline}"));
            }
        }
        replacements.sort_unstable_by_key(|(span, _)| std::cmp::Reverse(span.start));
        for (span, value) in replacements {
            updated.replace_range(span, value);
        }
        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn documented_settings_load_and_unknown_settings_are_reported() {
        let docs = include_str!("../docs/configuration.md");
        let example = docs
            .split("```toml\n")
            .nth(1)
            .and_then(|rest| rest.split("```").next())
            .unwrap();
        let (config, warning) = Config::parse(example).unwrap();
        assert_eq!(warning, None);
        assert!(config.update_check);
        assert_eq!(example.lines().count(), KNOWN_SETTINGS.len());

        let (config, warning) =
            Config::parse("tab_size = 2\nfuture_option = true\ntheme = \"light\"\n").unwrap();
        assert_eq!((config.tab_size, config.theme), (2, Theme::Light));
        assert_eq!(warning.unwrap(), "Ignored unknown settings: future_option");
        assert!(Config::parse("tab_size = \"wide\"\n").is_err());
    }

    #[test]
    fn a_new_configuration_file_and_its_folder_are_private() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/ferlie/config.toml");
        let config = Config {
            theme: Theme::Light,
            ..Config::default()
        };
        config.save_appearance_to(&path).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("theme = \"light\""));
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }
}
