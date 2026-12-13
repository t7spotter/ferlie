use crate::{
    config,
    document::{has_binary_control, Document, MAX_TEXT_BYTES},
};
use ropey::Rope;
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{self, BufWriter, Read, Write},
    os::{
        fd::AsRawFd,
        unix::ffi::OsStrExt,
        unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const MAX_FILE_BYTES: u64 = MAX_TEXT_BYTES as u64;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    dev: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Stamp {
    /// Whether the last change is within the coarsest common timestamp resolution, two
    /// seconds on FAT, so another write now could leave the same times.
    fn recent(self) -> bool {
        let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
            return true;
        };
        let now = (now.as_secs() as i64, i64::from(now.subsec_nanos()));
        let (seconds, nanoseconds) = self.changed;
        let elapsed = (now.0 - seconds) * 1_000_000_000 + (now.1 - nanoseconds);
        elapsed < 3_000_000_000
    }
}

impl From<&Metadata> for Stamp {
    fn from(meta: &Metadata) -> Self {
        Self {
            dev: meta.dev(),
            inode: meta.ino(),
            size: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

pub struct Location {
    pub display: PathBuf,
    target: PathBuf,
    original: Option<Stamp>,
    pub read_only: bool,
    /// Saving replaces the file through a temporary file in its folder.
    pub folder_writable: bool,
}

impl Location {
    pub fn resolve(path: &Path) -> io::Result<Self> {
        let display = absolute(path)?;
        match fs::canonicalize(&display) {
            Ok(target) => {
                let meta = fs::symlink_metadata(&target)?;
                ensure_regular(&meta)?;
                let read_only = meta.mode() & 0o222 == 0
                    || meta.nlink() > 1
                    || open_regular(&target, true).is_err();
                let folder_writable = writable(parent(&target));
                Ok(Self {
                    display,
                    target,
                    original: Some(Stamp::from(&meta)),
                    read_only,
                    folder_writable,
                })
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if fs::symlink_metadata(&display).is_ok() {
                    return Err(io::Error::other("The path is a broken symbolic link"));
                }
                if display.as_os_str().as_bytes().ends_with(b"/") {
                    return Err(io::Error::other(
                        "Enter a file path without a trailing slash",
                    ));
                }
                let name = display
                    .file_name()
                    .ok_or_else(|| io::Error::other("Enter a filename"))?;
                let parent = fs::canonicalize(parent(&display))?;
                Ok(Self {
                    folder_writable: writable(&parent),
                    target: parent.join(name),
                    display,
                    original: None,
                    read_only: false,
                })
            }
            Err(error) => Err(error),
        }
    }

    /// False for a path that names a file Ferlie will create on the first save.
    pub fn exists(&self) -> bool {
        self.original.is_some()
    }

    pub fn same_target(&self, other: &Self) -> bool {
        self.target == other.target
    }

    /// Confirms that the target still holds the text this editor last read or wrote.
    /// A metadata-only change (chmod, touch, attributes) passes after a byte comparison.
    /// With `compare`, the bytes are compared even when the stamp is unchanged, because
    /// timestamps are coarse and a same-size write can leave the stamp identical.
    fn validate(&self, doc: &Document, compare: bool) -> io::Result<Option<Metadata>> {
        let resolved = Self::resolve(&self.display).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Cannot verify the original file · {error}"),
            )
        })?;
        let changed = || io::Error::other("File changed on disk · use Save as for a new path");
        if self.target != resolved.target {
            return Err(changed());
        }
        let current = match (self.original, resolved.original) {
            (Some(original), Some(current)) if original != current => {
                let same_file = (original.dev, original.inode, original.size)
                    == (current.dev, current.inode, current.size);
                if !same_file || !content_matches(&self.target, doc)? {
                    return Err(changed());
                }
                Some(current)
            }
            (Some(original), Some(current)) if original == current => {
                if compare && !content_matches(&self.target, doc)? {
                    return Err(changed());
                }
                Some(current)
            }
            (None, None) => None,
            _ => return Err(changed()),
        };
        if resolved.read_only {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "File is read-only or has multiple hard links · use Save as for a new path",
            ));
        }
        if current.is_some() {
            let meta = fs::symlink_metadata(&self.target)?;
            ensure_regular(&meta)?;
            if current != Some(Stamp::from(&meta)) {
                return Err(io::Error::other(
                    "File changed on disk · use Save as for a new path",
                ));
            }
            return Ok(Some(meta));
        }
        Ok(None)
    }
}

/// Compares the file with the text as last opened or saved, without loading it whole.
fn content_matches(path: &Path, doc: &Document) -> io::Result<bool> {
    let mut file = open_regular(path, false)?;
    let bom: &[u8] = if doc.bom { &[0xEF, 0xBB, 0xBF] } else { &[] };
    let expected = std::iter::once(bom).chain(doc.saved_text().chunks().map(str::as_bytes));
    let mut buffer = vec![0; 64 * 1024];
    let mut pending: &[u8] = &[];
    let mut expected = expected.peekable();
    loop {
        let read = file.read(&mut buffer)?;
        let mut actual = &buffer[..read];
        if read == 0 {
            return Ok(pending.is_empty() && expected.all(<[u8]>::is_empty));
        }
        while !actual.is_empty() {
            if pending.is_empty() {
                match expected.next() {
                    Some(chunk) => pending = chunk,
                    None => return Ok(false),
                }
                continue;
            }
            let length = pending.len().min(actual.len());
            if pending[..length] != actual[..length] {
                return Ok(false);
            }
            pending = &pending[length..];
            actual = &actual[length..];
        }
    }
}

fn absolute(path: &Path) -> io::Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(io::Error::other("Enter a filename"));
    }
    if path.is_absolute() {
        Ok(path.to_owned())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new("/"))
}

fn writable(directory: &Path) -> bool {
    let mut path = directory.as_os_str().as_bytes().to_vec();
    path.push(0);
    // SAFETY: the path is NUL-terminated and outlives the call.
    unsafe { libc::access(path.as_ptr().cast(), libc::W_OK) == 0 }
}

fn ensure_regular(meta: &Metadata) -> io::Result<()> {
    if meta.is_file() {
        Ok(())
    } else {
        Err(io::Error::other("Only regular text files can be opened"))
    }
}

fn open_regular(path: &Path, write: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    ensure_regular(&file.metadata()?)?;
    Ok(file)
}

pub fn open(path: &Path) -> io::Result<(Document, Location)> {
    let location = Location::resolve(path)?;
    Ok((read(&location)?, location))
}

pub fn read(location: &Location) -> io::Result<Document> {
    let Some(stamp) = location.original else {
        return Ok(Document::new(Rope::new(), false, false));
    };
    let file = open_regular(&location.target, false)?;
    let mut bytes = Vec::new();
    if stamp.size > MAX_FILE_BYTES {
        return Err(io::Error::other("File exceeds the 128 MiB editing limit"));
    }
    (&file).take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::other("File exceeds the 128 MiB editing limit"));
    }
    if stamp != Stamp::from(&file.metadata()?)
        || stamp != Stamp::from(&fs::symlink_metadata(&location.target)?)
    {
        return Err(io::Error::other("File changed while opening · try again"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Binary or non-UTF-8 file · Ferlie opens UTF-8 text",
        )
    })?;
    if has_binary_control(&bytes) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File contains binary control bytes",
        ));
    }
    let (bom, text) = match text.strip_prefix('\u{feff}') {
        Some(text) => (true, text),
        None => (false, text),
    };
    let crlf = text
        .as_bytes()
        .iter()
        .position(|&b| b == b'\n')
        .is_some_and(|at| at > 0 && text.as_bytes()[at - 1] == b'\r');
    Ok(Document::new(Rope::from_str(text), crlf, bom))
}

pub fn new_location(path: &Path) -> io::Result<Location> {
    let location = Location::resolve(path)?;
    if location.original.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "That file exists · choose a new path",
        ));
    }
    Ok(location)
}

fn write_document(output: impl Write, doc: &Document) -> io::Result<()> {
    let mut output = BufWriter::with_capacity(64 * 1024, output);
    if doc.bom {
        output.write_all(&[0xEF, 0xBB, 0xBF])?;
    }
    for chunk in doc.text().chunks() {
        output.write_all(chunk.as_bytes())?;
    }
    output.flush()
}

pub enum Save {
    Unchanged,
    Written { warning: Option<String> },
}

pub fn save(doc: &mut Document, location: &mut Location) -> io::Result<Save> {
    if location.original.is_some() && !doc.dirty() {
        return Ok(Save::Unchanged);
    }
    let metadata = location.validate(doc, true)?;
    let folder = parent(&location.target);
    let directory = File::open(folder)?;
    let temp = if location.original.is_some() {
        // A replacement stays private until it receives the original permissions.
        NamedTempFile::new_in(folder)
    } else {
        // New files follow the umask, as files created by other programs do.
        tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o666))
            .tempfile_in(folder)
    };
    let mut temp = temp.map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "Cannot write in this folder ({}) · use Save as",
                error.kind()
            ),
        )
    })?;
    write_document(&mut temp, doc)?;
    if let Some(meta) = metadata {
        let source = open_regular(&location.target, false)?;
        copy_metadata(&source, temp.as_file(), &meta)?;
    }
    temp.as_file().sync_all()?;
    // The final check compares bytes again only when a write since the first check could
    // share the recorded timestamps. Otherwise any write changes the stamp.
    location.validate(doc, location.original.is_some_and(|stamp| stamp.recent()))?;
    let file = if location.original.is_some() {
        temp.persist(&location.target)?
    } else {
        temp.persist_noclobber(&location.target)?
    };
    let mut warning = None;
    match file.metadata() {
        Ok(meta) => location.original = Some(Stamp::from(&meta)),
        Err(error) => warning = Some(format!("Saved · could not verify new metadata: {error}")),
    }
    if let Err(error) = directory.sync_all() {
        warning = Some(format!(
            "Saved · could not synchronize the directory: {error}"
        ));
    }
    doc.mark_saved();
    Ok(Save::Written { warning })
}

fn copy_metadata(source: &File, destination: &File, source_meta: &Metadata) -> io::Result<()> {
    let meta = destination.metadata()?;
    if (meta.uid(), meta.gid()) != (source_meta.uid(), source_meta.gid()) {
        // The descriptors remain open throughout the operation.
        if unsafe {
            libc::fchown(
                destination.as_raw_fd(),
                source_meta.uid(),
                source_meta.gid(),
            )
        } != 0
        {
            return Err(io::Error::other(format!(
                "Cannot preserve file ownership · {} · use Save as for a new path",
                io::Error::last_os_error()
            )));
        }
    }
    destination.set_permissions(fs::Permissions::from_mode(source_meta.mode() & 0o7777))?;
    copy_attributes(source, destination)?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_attributes(source: &File, destination: &File) -> io::Result<()> {
    use xattr::FileExt;
    for name in source.list_xattr()? {
        let value = source
            .get_xattr(&name)?
            .ok_or_else(|| io::Error::other("File attributes changed during save"))?;
        destination.set_xattr(&name, &value)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn copy_attributes(source: &File, destination: &File) -> io::Result<()> {
    // fcopyfile operates on the opened files and preserves ACLs and extended attributes.
    let result = unsafe {
        libc::fcopyfile(
            source.as_raw_fd(),
            destination.as_raw_fd(),
            std::ptr::null_mut(),
            libc::COPYFILE_ACL | libc::COPYFILE_XATTR,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn recover(doc: &Document) -> io::Result<PathBuf> {
    let directory = config::recovery_dir()
        .ok_or_else(|| io::Error::other("No recovery directory is configured."))?;
    config::create_private_dir(&directory)?;
    let mut temp = tempfile::Builder::new()
        .prefix("draft-")
        .suffix(".txt")
        .tempfile_in(directory)?;
    write_document(&mut temp, doc)?;
    temp.as_file().sync_all()?;
    let (_, path) = temp.keep()?;
    File::open(parent(&path))?.sync_all()?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::document::Edit;
    use std::os::unix::fs::symlink;

    #[test]
    fn unchanged_save_preserves_identity_and_edited_save_preserves_link_and_format() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("actual");
        let alias = directory.path().join("alias");
        fs::write(&path, b"\xef\xbb\xbfalpha\r\nbeta\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        symlink("actual", &alias).unwrap();
        let (mut doc, mut location) = open(&alias).unwrap();
        let metadata = fs::metadata(&path).unwrap();
        assert!(matches!(
            save(&mut doc, &mut location).unwrap(),
            Save::Unchanged
        ));
        assert_eq!(fs::metadata(&path).unwrap().ino(), metadata.ino());
        doc.insert("X", Edit::Atomic);
        save(&mut doc, &mut location).unwrap();
        assert!(fs::symlink_metadata(&alias).unwrap().is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"\xef\xbb\xbfXalpha\r\nbeta\n");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_extended_attributes_survive_replacement() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file");
        fs::write(&path, "text").unwrap();
        if let Err(error) = xattr::set(&path, "user.ferlie-test", b"preserve me") {
            assert_eq!(error.raw_os_error(), Some(libc::ENOTSUP));
            return;
        }
        let (mut doc, mut location) = open(&path).unwrap();
        doc.insert("X", Edit::Atomic);
        save(&mut doc, &mut location).unwrap();
        assert_eq!(
            xattr::get(&path, "user.ferlie-test").unwrap().as_deref(),
            Some(b"preserve me".as_slice())
        );
    }

    #[test]
    fn new_files_follow_the_umask() {
        let output = std::process::Command::new("sh")
            .args(["-c", "umask"])
            .output()
            .unwrap();
        let umask =
            u32::from_str_radix(String::from_utf8(output.stdout).unwrap().trim(), 8).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("new.sh");
        let (mut doc, mut location) = open(&path).unwrap();
        doc.insert("echo hi\n", Edit::Atomic);
        save(&mut doc, &mut location).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o666 & !umask);
        assert_eq!(fs::read(&path).unwrap(), b"echo hi\n");
    }

    #[test]
    fn competing_writers_do_not_destroy_either_version() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file");
        let (mut doc, mut location) = open(&path).unwrap();
        doc.insert("first", Edit::Atomic);
        fs::write(&path, "second").unwrap();
        assert!(save(&mut doc, &mut location).is_err());
        assert!(doc.dirty());
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let (mut doc, mut location) = open(&path).unwrap();
        doc.insert("first", Edit::Atomic);
        fs::write(&path, "third").unwrap();
        assert!(save(&mut doc, &mut location).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "third");
    }

    #[test]
    fn metadata_only_changes_save_but_hidden_content_changes_do_not() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file");
        fs::write(&path, b"\xef\xbb\xbfalpha\r\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let (mut doc, mut location) = open(&path).unwrap();
        doc.insert("X", Edit::Atomic);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(matches!(
            save(&mut doc, &mut location).unwrap(),
            Save::Written { .. }
        ));
        assert_eq!(fs::read(&path).unwrap(), b"\xef\xbb\xbfXalpha\r\n");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);

        // Same size and restored modification time, but different bytes.
        doc.insert("Y", Edit::Atomic);
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        fs::write(&path, b"\xef\xbb\xbfQalpha\r\n").unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        let error = save(&mut doc, &mut location).err().unwrap();
        assert!(error.to_string().contains("changed on disk"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), b"\xef\xbb\xbfQalpha\r\n");
        assert!(doc.dirty());
    }

    #[test]
    fn same_size_changes_within_one_timestamp_tick_are_detected() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file");
        fs::write(&path, "original\n").unwrap();
        let (mut doc, mut location) = open(&path).unwrap();
        doc.insert("edit ", Edit::Atomic);
        fs::write(&path, "external\n").unwrap();
        // Coarse timestamps can make the stamp match after such a write.
        location.original = Some(Stamp::from(&fs::symlink_metadata(&path).unwrap()));
        let error = save(&mut doc, &mut location).err().unwrap();
        assert!(error.to_string().contains("changed on disk"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "external\n");
    }

    #[test]
    fn only_recently_changed_files_get_a_second_comparison() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file");
        fs::write(&path, "text").unwrap();
        let mut stamp = Stamp::from(&fs::metadata(&path).unwrap());
        assert!(stamp.recent());
        stamp.changed.0 -= 10;
        assert!(!stamp.recent());
        stamp.changed.0 += 3_600;
        assert!(
            stamp.recent(),
            "a change time in the future is treated as recent"
        );
    }

    #[test]
    fn rejects_binary_and_handles_read_only_and_hard_links() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file");
        fs::write(&path, b"a\0\xff").unwrap();
        assert!(open(&path).is_err());
        fs::write(&path, "text").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o440)).unwrap();
        let (mut doc, mut location) = open(&path).unwrap();
        assert!(location.read_only);
        doc.insert("new", Edit::Atomic);
        assert_eq!(
            save(&mut doc, &mut location).err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        fs::hard_link(&path, directory.path().join("link")).unwrap();
        assert!(open(&path).unwrap().1.read_only);
    }
}
