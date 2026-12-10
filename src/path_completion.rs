use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
};

/// A snapshot of one directory. Typing within that directory only filters the snapshot.
#[derive(Default)]
pub struct Completion {
    directory: Option<PathBuf>,
    entries: Vec<String>,
    pub choices: Vec<String>,
    pub selected: Option<usize>,
    pub offset: usize,
}

impl Completion {
    pub fn refresh(&mut self, text: &str, cursor: usize, directories_only: bool) {
        self.choices.clear();
        self.selected = None;
        self.offset = 0;
        if text.is_empty() {
            return;
        }
        if text == "~" && cursor == text.len() && expand("~/").is_dir() {
            self.choices.push("~/".into());
            return;
        }
        let part = component(text, cursor);
        let parent = &text[..part.start];
        let prefix = &text[part.start..cursor];
        let directory = if parent.is_empty() {
            PathBuf::from(".")
        } else {
            expand(parent)
        };
        if self.directory.as_ref() != Some(&directory) {
            self.entries = directory_entries(&directory);
            self.directory = Some(directory);
        }
        let directories_only = directories_only || part.end < text.len();
        let typed = &text[part];
        self.choices.extend(
            self.entries
                .iter()
                .filter(|name| {
                    (prefix.starts_with('.') || !name.starts_with('.'))
                        && matches_prefix(name, prefix)
                        && (name.ends_with('/') || !directories_only && name.as_str() != typed)
                })
                .cloned(),
        );
    }

    pub fn move_selection(&mut self, amount: isize) {
        let Some(last) = self.choices.len().checked_sub(1) else {
            return;
        };
        self.selected = Some(match self.selected {
            Some(index) => index.saturating_add_signed(amount).min(last),
            None if amount < 0 => last,
            None => 0,
        });
    }

    pub fn selected_or_exact_directory(&self, text: &str, cursor: usize) -> Option<usize> {
        self.selected.or_else(|| {
            let typed = &text[component(text, cursor)];
            self.choices.iter().position(|name| {
                name.strip_suffix('/')
                    .is_some_and(|name| name.len() == typed.len() && matches_prefix(name, typed))
            })
        })
    }

    pub fn accept(&self, index: usize, text: &mut String, cursor: &mut usize) -> bool {
        let Some(choice) = self.choices.get(index) else {
            return false;
        };
        let part = component(text, *cursor);
        *cursor = part.start + choice.len();
        let value = if part.end < text.len() {
            choice.trim_end_matches('/')
        } else {
            choice
        };
        text.replace_range(part, value);
        true
    }

    pub fn visible_choices(&mut self, rows: usize) -> Range<usize> {
        let total = self.choices.len();
        if rows == 0 {
            return 0..0;
        }
        if let Some(selected) = self.selected {
            self.offset = self
                .offset
                .clamp((selected + 1).saturating_sub(rows), selected);
        }
        self.offset = self.offset.min(total.saturating_sub(rows));
        self.offset..(self.offset + rows).min(total)
    }
}

fn component(text: &str, cursor: usize) -> Range<usize> {
    let start = text[..cursor].rfind('/').map_or(0, |slash| slash + 1);
    let end = text[cursor..]
        .find('/')
        .map_or(text.len(), |slash| cursor + slash);
    start..end
}

fn matches_prefix(name: &str, prefix: &str) -> bool {
    name.starts_with(prefix)
        || cfg!(target_os = "macos")
            && name
                .as_bytes()
                .get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn directory_entries(path: &Path) -> Vec<String> {
    let Ok(read_dir) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut entries = vec!["./".into(), "../".into()];
    entries.extend(read_dir.flatten().filter_map(|entry| {
        let mut name = entry.file_name().into_string().ok()?;
        if name.chars().any(char::is_control) {
            return None;
        }
        let mut kind = entry.file_type().ok()?;
        if kind.is_symlink() {
            kind = fs::metadata(entry.path()).ok()?.file_type();
        }
        if kind.is_dir() {
            name.push('/');
        } else if !kind.is_file() {
            return None;
        }
        Some(name)
    }));
    entries.sort_unstable_by(|a, b| {
        b.ends_with('/')
            .cmp(&a.ends_with('/'))
            .then_with(|| a.cmp(b))
    });
    entries
}

pub fn expand(text: &str) -> PathBuf {
    if let Some(rest) = text.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest.trim_start_matches('/'));
        }
    }
    PathBuf::from(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completing_a_directory_preserves_following_components() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().display();
        fs::create_dir_all(directory.path().join("project space/nested")).unwrap();
        let mut text = format!("{root}/prwrong/nested");
        let mut cursor = format!("{root}/pr").len();
        let mut completion = Completion::default();
        completion.refresh(&text, cursor, false);
        assert_eq!(completion.choices, ["project space/"]);
        assert!(completion.accept(0, &mut text, &mut cursor));
        assert_eq!(text, format!("{root}/project space/nested"));
        assert_eq!(&text[cursor..], "nested");
    }

    #[test]
    fn filters_hidden_entries_and_existing_files_for_save_as() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().display();
        let projects = directory.path().join("projects");
        fs::create_dir(&projects).unwrap();
        fs::create_dir(directory.path().join(".private")).unwrap();
        fs::write(directory.path().join("report.txt"), "report").unwrap();
        std::os::unix::fs::symlink(&projects, directory.path().join("alias")).unwrap();
        let mut completion = Completion::default();

        let text = format!("{root}/");
        completion.refresh(&text, text.len(), false);
        assert_eq!(completion.choices, ["alias/", "projects/", "report.txt"]);
        completion.refresh(&text, text.len(), true);
        assert_eq!(completion.choices, ["alias/", "projects/"]);
        let text = format!("{root}/.pr");
        completion.refresh(&text, text.len(), true);
        assert_eq!(completion.choices, [".private/"]);
    }
}
