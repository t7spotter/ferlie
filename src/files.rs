use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsString,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::{Duration, Instant},
};

const MAX_ENTRIES: usize = 4096;
const MAX_CACHED_ENTRIES: usize = 32768;
const CHECK_INTERVAL: Duration = Duration::from_millis(750);
const BACKGROUND_REQUESTS: usize = 4;

struct Entry {
    name: OsString,
    directory: bool,
    symlink: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DirectoryStamp {
    device: u64,
    inode: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl DirectoryStamp {
    fn new(metadata: &fs::Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

struct Listing {
    entries: Vec<Entry>,
    truncated: bool,
    stamp: DirectoryStamp,
}

struct Request {
    id: u64,
    path: PathBuf,
    root: bool,
    since: Option<DirectoryStamp>,
}

type Response = (u64, PathBuf, io::Result<Option<Listing>>);

struct Worker {
    requests: SyncSender<Request>,
    results: Receiver<Response>,
}

impl Worker {
    fn start() -> io::Result<Self> {
        let (requests, jobs) = mpsc::sync_channel::<Request>(8);
        let (results, responses) = mpsc::sync_channel(2);
        thread::Builder::new()
            .name("ferlie-files".into())
            .spawn(move || {
                while let Ok(request) = jobs.recv() {
                    let listing = list(&request);
                    if results.send((request.id, request.path, listing)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            requests,
            results: responses,
        })
    }
}

fn list(request: &Request) -> io::Result<Option<Listing>> {
    let metadata = if request.root {
        fs::metadata(&request.path)?
    } else {
        fs::symlink_metadata(&request.path)?
    };
    if !metadata.is_dir() {
        return Err(io::Error::other("The folder is no longer a directory"));
    }
    // Capture the stamp before enumeration so a concurrent change is seen on
    // the next check even if the current read missed the affected entry.
    let stamp = DirectoryStamp::new(&metadata);
    if request.since == Some(stamp) {
        return Ok(None);
    }
    let mut listing = Listing {
        entries: Vec::new(),
        truncated: false,
        stamp,
    };
    for entry in fs::read_dir(&request.path)? {
        if listing.entries.len() == MAX_ENTRIES {
            listing.truncated = true;
            break;
        }
        let entry = entry?;
        // Without d_type the kind needs an lstat, and the entry may vanish first.
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        listing.entries.push(Entry {
            name: entry.file_name(),
            directory: kind.is_dir(),
            symlink: kind.is_symlink(),
        });
    }
    listing.entries.sort_unstable_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(Some(listing))
}

#[derive(Default)]
struct Node {
    listing: Option<io::Result<Listing>>,
    stamp: Option<DirectoryStamp>,
    pending: Option<u64>,
}

pub enum RowKind {
    Folder(bool),
    File,
    Link,
    Message,
}

pub struct Row {
    pub path: PathBuf,
    pub label: String,
    pub depth: usize,
    pub kind: RowKind,
    pub retry: bool,
}

#[derive(Default)]
pub struct Files {
    pub root: PathBuf,
    pub visible: bool,
    pub hide_dotfiles: bool,
    pub offset: usize,
    pub selected: usize,
    pub rows: Vec<Row>,
    cache: HashMap<PathBuf, Node>,
    worker: Option<Worker>,
    next_id: u64,
    pending: usize,
    checks: VecDeque<PathBuf>,
    next_check: Option<Instant>,
}

impl Files {
    pub fn busy(&self) -> bool {
        self.pending > 0
    }

    pub fn open_root(&mut self, path: PathBuf) {
        self.root = path;
        self.offset = 0;
        self.selected = 0;
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.cache.clear();
        self.checks.clear();
        self.next_check = None;
        let root = self.root.clone();
        self.load(root);
    }

    pub fn ensure_root(&mut self) {
        if !self.cache.contains_key(&self.root) {
            self.refresh();
        }
        self.checks.clear();
        self.next_check = None;
    }

    pub fn refresh_parent(&mut self, path: &Path) {
        if let Some(parent) = path
            .parent()
            .filter(|parent| self.cache.contains_key(*parent))
        {
            self.load(parent.to_owned());
        }
    }

    pub fn load(&mut self, path: PathBuf) {
        if let Err(error) = self.request(&path, None) {
            let node = self.cache.entry(path).or_default();
            if node.listing.is_none() {
                node.listing = Some(Err(error));
            }
        }
        self.rebuild();
    }

    fn request(&mut self, path: &Path, since: Option<DirectoryStamp>) -> io::Result<()> {
        if self
            .cache
            .get(path)
            .is_some_and(|node| node.pending.is_some())
        {
            return Ok(());
        }
        if self.worker.is_none() {
            self.worker = Some(Worker::start()?);
        }
        let id = self.next_id;
        self.worker
            .as_ref()
            .unwrap()
            .requests
            .try_send(Request {
                id,
                path: path.to_owned(),
                root: path == self.root,
                since,
            })
            .map_err(|_| io::Error::other("Directory reader busy"))?;
        self.next_id += 1;
        self.pending += 1;
        self.cache.entry(path.to_owned()).or_default().pending = Some(id);
        Ok(())
    }

    fn check_expanded(&mut self) {
        if !self.visible {
            return;
        }
        let now = Instant::now();
        if self.checks.is_empty() && self.next_check.is_none_or(|next| now >= next) {
            self.checks.extend(self.cache.keys().cloned());
            self.next_check = Some(now + CHECK_INTERVAL);
        }
        while self.pending < BACKGROUND_REQUESTS {
            let Some(path) = self.checks.pop_front() else {
                break;
            };
            if let Some(node) = self.cache.get(&path) {
                // Failed reads are retried on the next sweep or from the error row.
                // Existing listings stay visible during I/O.
                let _ = self.request(&path, node.stamp);
            }
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some((id, path, result)) = self
            .worker
            .as_ref()
            .and_then(|worker| worker.results.try_recv().ok())
        {
            self.pending -= 1;
            let Some(node) = self
                .cache
                .get_mut(&path)
                .filter(|node| node.pending == Some(id))
            else {
                continue;
            };
            node.pending = None;
            let listing = match result {
                Ok(None) => continue,
                Err(error) => {
                    let same_error = matches!(&node.listing, Some(Err(previous))
                        if previous.kind() == error.kind() && previous.to_string() == error.to_string());
                    if same_error {
                        continue;
                    }
                    Err(error)
                }
                Ok(Some(listing)) => Ok(listing),
            };
            node.stamp = listing.as_ref().ok().map(|listing| listing.stamp);
            node.listing = None;
            self.prune_children(&path, listing.as_ref().ok());
            let listing = listing.and_then(|listing| {
                if listing.entries.len() + self.cache_size() <= MAX_CACHED_ENTRIES {
                    Ok(listing)
                } else {
                    self.prune_children(&path, None);
                    Err(io::Error::other(
                        "Tree limit reached · collapse a folder and retry",
                    ))
                }
            });
            self.cache.get_mut(&path).unwrap().listing = Some(listing);
            changed = true;
        }
        self.check_expanded();
        if changed {
            self.rebuild();
        }
        changed
    }

    fn prune_children(&mut self, path: &Path, listing: Option<&Listing>) {
        let directories: HashSet<_> = listing
            .into_iter()
            .flat_map(|listing| &listing.entries)
            .filter(|entry| entry.directory)
            .map(|entry| entry.name.as_os_str())
            .collect();
        self.cache.retain(|entry, _| {
            let child = entry
                .strip_prefix(path)
                .ok()
                .and_then(|suffix| suffix.components().next());
            child.is_none_or(|child| directories.contains(child.as_os_str()))
        });
    }

    fn cache_size(&self) -> usize {
        self.cache
            .values()
            .filter_map(|node| node.listing.as_ref()?.as_ref().ok())
            .map(|listing| listing.entries.len())
            .sum()
    }

    pub fn toggle(&mut self, path: PathBuf) {
        if self.cache.contains_key(&path) {
            self.cache.retain(|entry, _| !entry.starts_with(&path));
            self.rebuild();
        } else {
            self.load(path);
        }
    }

    pub fn rebuild(&mut self) {
        let old = self.rows.get(self.selected).map(|row| row.path.clone());
        let top = self
            .rows
            .get(self.offset)
            .filter(|_| self.offset > 0)
            .map(|row| row.path.clone());
        self.rows.clear();
        self.rows.push(Row {
            path: self.root.clone(),
            label: self
                .root
                .file_name()
                .unwrap_or(self.root.as_os_str())
                .to_string_lossy()
                .into_owned(),
            depth: 0,
            kind: RowKind::Folder(self.cache.contains_key(&self.root)),
            retry: false,
        });

        enum Work<'a> {
            Children(PathBuf, usize),
            Entry(Row),
            Error(&'a Path, usize, &'a str),
        }
        let mut stack = vec![Work::Children(self.root.clone(), 1)];
        while let Some(work) = stack.pop() {
            let (path, depth) = match work {
                Work::Children(path, depth) => (path, depth),
                Work::Entry(row) => {
                    if matches!(row.kind, RowKind::Folder(true)) {
                        stack.push(Work::Children(row.path.clone(), row.depth + 1));
                    }
                    self.rows.push(row);
                    continue;
                }
                Work::Error(path, depth, label) => {
                    self.rows.push(message(path, depth, label, false));
                    continue;
                }
            };
            let listing = self
                .cache
                .get_key_value(&path)
                .map(|(key, node)| (key, node.listing.as_ref()));
            match listing {
                Some((key, Some(Ok(listing)))) => {
                    if listing.truncated {
                        stack.push(Work::Error(key, depth, "Listing limited to 4096 entries"));
                    }
                    for entry in listing.entries.iter().rev().filter(|entry| {
                        !self.hide_dotfiles || !entry.name.as_bytes().starts_with(b".")
                    }) {
                        let path = path.join(&entry.name);
                        let kind = if entry.directory {
                            RowKind::Folder(self.cache.contains_key(&path))
                        } else if entry.symlink {
                            RowKind::Link
                        } else {
                            RowKind::File
                        };
                        stack.push(Work::Entry(Row {
                            path,
                            kind,
                            depth,
                            retry: false,
                            label: entry.name.to_string_lossy().into_owned(),
                        }));
                    }
                }
                Some((_, None)) => self.rows.push(message(&path, depth, "Loading…", false)),
                Some((_, Some(Err(error)))) => {
                    let label = format!("{error} · click to retry");
                    self.rows.push(message(&path, depth, &label, true));
                }
                None => {}
            }
        }
        self.selected = old
            .and_then(|path| self.rows.iter().position(|row| row.path == path))
            .unwrap_or(self.selected.min(self.rows.len() - 1));
        if let Some(offset) = top.and_then(|path| self.rows.iter().position(|row| row.path == path))
        {
            self.offset = offset;
        }
    }

    pub fn scroll(&mut self, delta: isize, height: usize) {
        self.offset = self
            .offset
            .saturating_add_signed(delta)
            .min(self.rows.len().saturating_sub(height));
    }

    pub fn reveal(&mut self, height: usize) {
        if height > 0 {
            self.offset = self
                .offset
                .clamp((self.selected + 1).saturating_sub(height), self.selected);
        }
    }

    pub fn parent_row(&self) -> Option<usize> {
        let parent = self.rows.get(self.selected)?.path.parent()?;
        self.rows.iter().position(|row| row.path == parent)
    }
}

fn message(path: &Path, depth: usize, label: &str, retry: bool) -> Row {
    Row {
        path: path.to_owned(),
        label: label.into(),
        depth,
        kind: RowKind::Message,
        retry,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obsolete_listing_cannot_replace_the_new_root() {
        let one = tempfile::tempdir().unwrap();
        let two = tempfile::tempdir().unwrap();
        fs::write(one.path().join("old"), "").unwrap();
        fs::write(two.path().join("new"), "").unwrap();
        fs::write(two.path().join(".private"), "").unwrap();
        let mut files = Files::default();
        files.open_root(one.path().to_owned());
        files.open_root(two.path().to_owned());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while files.busy() && std::time::Instant::now() < deadline {
            files.poll();
            thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!files.busy());
        assert_eq!(files.rows.len(), 3);
        assert_eq!(files.rows[1].label, ".private");
        files.hide_dotfiles = true;
        files.rebuild();
        assert_eq!(files.rows.len(), 2);
        assert_eq!(files.rows[1].label, "new");
    }
}
