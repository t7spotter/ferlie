use crate::config::{self, COMMAND};
use std::{
    env,
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{ffi::OsStrExt, fs::MetadataExt, fs::OpenOptionsExt, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

const REPOSITORY: &str = "t7spotter/ferlie";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const DISABLE: &str = "FERLIE_NO_UPDATE_CHECK";
const STATE_FILE: &str = "update-check";
const NOTICE_FILE: &str = "update-notice";
const LOCK_FILE: &str = "update-check.lock";
const DAY: u64 = 24 * 60 * 60;
/// A request cut short by a quick exit is retried after this delay, not on every launch.
const RETRY: u64 = 60 * 60;

/// A background release check. Dropping the editor never waits for the network:
/// [`Check::stop`] ends a request that is still running.
pub struct Check {
    request: Arc<Mutex<u32>>,
}

impl Check {
    pub fn stop(self) {
        if let Ok(request) = self.request.lock() {
            if *request != 0 {
                // SAFETY: the identifier belongs to an unreaped child. The checker clears
                // it under this lock before reaping, so it cannot name another process.
                unsafe { libc::kill(*request as libc::pid_t, libc::SIGKILL) };
            }
        }
    }
}

/// Starts a check at most once a day and returns a cached notice for the footer.
pub fn start(enabled_in_config: bool) -> (Option<String>, Option<Check>) {
    if !enabled_in_config || disabled_by_environment() || installation().is_none() {
        return (None, None);
    }
    let Some(directory) = config::state_dir() else {
        return (None, None);
    };
    let state = State::load(&directory.join(STATE_FILE));
    let notice = state.newer().map(|version| {
        format!(
            "Ferlie {version} is available{}",
            if updatable() {
                " · run ferlie --update"
            } else {
                ""
            }
        )
    });
    if !state.due(now()) {
        return (notice, None);
    }
    let request = Arc::new(Mutex::new(0));
    let check = Check {
        request: Arc::clone(&request),
    };
    let spawned = std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || check_in_background(&directory, &request));
    (notice, spawned.ok().map(|_| check))
}

/// Returns the line to print after the editor exits, at most once a day per version.
pub fn exit_notice(enabled_in_config: bool) -> Option<String> {
    if !enabled_in_config || disabled_by_environment() || installation().is_none() {
        return None;
    }
    let directory = config::state_dir()?;
    let state = State::load(&directory.join(STATE_FILE));
    let version = state.newer()?;
    let path = directory.join(NOTICE_FILE);
    let previous = read_small(&path).unwrap_or_default();
    let time = now();
    if let Some((shown, at)) = previous.trim().split_once(' ') {
        if shown == version
            && at
                .parse::<u64>()
                .is_ok_and(|at| at <= time && time - at < DAY)
        {
            return None;
        }
    }
    let _ = write_atomically(&directory, &path, &format!("{version} {time}\n"));
    Some(format!(
        "Ferlie {version} is available (you have {VERSION}).{}",
        if updatable() {
            " Update: ferlie --update"
        } else {
            ""
        }
    ))
}

fn disabled_by_environment() -> bool {
    let set = |value: Option<&str>| value.is_some_and(|value| !value.is_empty() && value != "0");
    set(option_env!("FERLIE_NO_UPDATE_CHECK"))
        || set(env::var_os(DISABLE).as_deref().and_then(OsStr::to_str))
}

fn check_in_background(directory: &Path, request: &Mutex<u32>) {
    // Only one running editor checks. The lock disappears with its holder.
    let Some(_lock) = lock(directory) else {
        return;
    };
    let path = directory.join(STATE_FILE);
    let mut state = State::load(&path);
    if !state.due(now()) {
        return;
    }
    state.attempted = Some(now());
    let _ = write_atomically(directory, &path, &state.render());
    match latest_release(request) {
        Request::Interrupted => return,
        Request::Failed => {}
        Request::Found(tag) => state.latest = Some(tag),
    }
    state.checked = Some(now());
    let _ = write_atomically(directory, &path, &state.render());
}

fn lock(directory: &Path) -> Option<File> {
    config::create_private_dir(directory).ok()?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(directory.join(LOCK_FILE))
        .ok()?;
    // SAFETY: the descriptor stays open for the duration of the call.
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    locked.then_some(file)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn read_small(path: &Path) -> Option<String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(4096).read_to_string(&mut text).ok()?;
    Some(text)
}

fn write_atomically(directory: &Path, path: &Path, text: &str) -> io::Result<()> {
    config::create_private_dir(directory)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".update-")
        .tempfile_in(directory)?;
    temp.write_all(text.as_bytes())?;
    temp.persist(path)?;
    Ok(())
}

#[derive(Default, Debug, PartialEq, Eq)]
struct State {
    /// When a request last finished, successfully or not.
    checked: Option<u64>,
    /// When a request last started, even if the editor exited before it finished.
    attempted: Option<u64>,
    latest: Option<String>,
}

impl State {
    fn load(path: &Path) -> Self {
        read_small(path).map_or_else(Self::default, |text| Self::parse(&text))
    }

    /// Ignores unknown or malformed lines so a damaged file only triggers a new check.
    fn parse(text: &str) -> Self {
        let mut state = Self::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("checked", value)) => state.checked = value.trim().parse().ok(),
                Some(("attempted", value)) => state.attempted = value.trim().parse().ok(),
                Some(("latest", value)) if release_version(value.trim()).is_some() => {
                    state.latest = Some(value.trim().to_owned());
                }
                _ => {}
            }
        }
        state
    }

    fn render(&self) -> String {
        let mut text = String::new();
        if let Some(checked) = self.checked {
            text.push_str(&format!("checked={checked}\n"));
        }
        if let Some(attempted) = self.attempted {
            text.push_str(&format!("attempted={attempted}\n"));
        }
        if let Some(latest) = &self.latest {
            text.push_str(&format!("latest={latest}\n"));
        }
        text
    }

    fn due(&self, now: u64) -> bool {
        let elapsed =
            |time: Option<u64>, period| time.is_none_or(|time| time > now || now - time >= period);
        elapsed(self.checked, DAY) && elapsed(self.attempted, RETRY)
    }

    /// The cached release version when it is newer than this build.
    fn newer(&self) -> Option<&str> {
        let tag = self.latest.as_deref()?;
        let remote = release_version(tag)?;
        let current = [
            env!("CARGO_PKG_VERSION_MAJOR").parse().ok()?,
            env!("CARGO_PKG_VERSION_MINOR").parse().ok()?,
            env!("CARGO_PKG_VERSION_PATCH").parse().ok()?,
        ];
        let newer =
            remote > current || (remote == current && !env!("CARGO_PKG_VERSION_PRE").is_empty());
        newer.then(|| tag.trim_start_matches('v'))
    }
}

enum Request {
    Found(String),
    Failed,
    Interrupted,
}

fn latest_release(request: &Mutex<u32>) -> Request {
    let releases = format!("https://github.com/{REPOSITORY}/releases");
    let child = Command::new("curl")
        .args([
            "--disable",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--head",
            "--location",
            "--fail",
            "--silent",
            "--max-time",
            "5",
            "--max-redirs",
            "3",
            "--output",
            "/dev/null",
            "--write-out",
            "%{url_effective}",
        ])
        .arg(format!("{releases}/latest"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Request::Failed;
    };
    if let Ok(mut current) = request.lock() {
        *current = child.id();
    }
    let mut output = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.by_ref().take(4096).read_to_string(&mut output);
    }
    if let Ok(mut current) = request.lock() {
        *current = 0;
    }
    let status = match child.wait() {
        Ok(status) => status,
        Err(_) => return Request::Failed,
    };
    if status.code().is_none() {
        return Request::Interrupted;
    }
    if !status.success() {
        return Request::Failed;
    }
    match output.trim().strip_prefix(&format!("{releases}/tag/")) {
        Some(tag) if release_version(tag).is_some() => Request::Found(tag.to_owned()),
        _ => Request::Failed,
    }
}

fn release_version(tag: &str) -> Option<[u64; 3]> {
    stable_version(tag.strip_prefix('v')?)
}

fn stable_version(text: &str) -> Option<[u64; 3]> {
    let mut numbers = text.split('.');
    let mut version = [0; 3];
    for part in &mut version {
        let digits = numbers.next()?;
        if digits.is_empty()
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
            || (digits.len() > 1 && digits.starts_with('0'))
        {
            return None;
        }
        *part = digits.parse().ok()?;
    }
    numbers.next().is_none().then_some(version)
}

/// Whether pip recorded a Ferlie install under `root`, such as `~/.local` for `pip install --user`.
fn pip_record(root: &Path) -> bool {
    let entries = |directory: PathBuf| fs::read_dir(directory).into_iter().flatten().flatten();
    ["lib", "lib64"]
        .into_iter()
        .flat_map(|lib| entries(root.join(lib)))
        .filter(|python| python.file_name().as_bytes().starts_with(b"python"))
        .flat_map(|python| ["site-packages", "dist-packages"].map(|dir| python.path().join(dir)))
        .flat_map(entries)
        .any(|entry| {
            let name = entry.file_name();
            let name = name.as_bytes();
            name.starts_with(b"ferlie-") && name.ends_with(b".dist-info")
        })
}

/// Names the package manager that owns an executable, if any.
fn package_manager(
    path: &Path,
    cargo_bin: Option<&Path>,
    mise_data: Option<&Path>,
) -> Option<&'static str> {
    let text = path.as_os_str().as_bytes();
    let contains = |needle: &[u8]| text.windows(needle.len()).any(|window| window == needle);
    // Homebrew keeps real files in its Cellar and links them into bin. A regular file in a
    // Homebrew prefix is someone else's install, so only the Cellar counts.
    if contains(b"/Cellar/") {
        Some("Homebrew")
    } else if path.starts_with("/nix/store") {
        Some("Nix")
    } else if path.starts_with("/snap") {
        Some("Snap")
    } else if cargo_bin.is_some_and(|bin| path.starts_with(bin)) {
        Some("Cargo")
    } else if contains(b"/mise/installs/")
        || contains(b"/installs/github-t7spotter-ferlie/")
        || mise_data.is_some_and(|data| path.starts_with(data.join("installs")))
    {
        Some("mise")
    } else if path.parent().and_then(Path::parent).is_some_and(pip_record) {
        // pip, pipx, uv, and uvx all leave an install record beside the bin folder, in a
        // virtual environment, a per-user prefix, or a system prefix.
        Some("your Python package manager")
    } else if (path.starts_with("/usr") && !path.starts_with("/usr/local"))
        || path.starts_with("/bin")
        || path.starts_with("/sbin")
    {
        Some("your system package manager")
    } else {
        None
    }
}

fn mise_data() -> Option<PathBuf> {
    env::var_os("MISE_DATA_DIR")
        .map(PathBuf::from)
        .and_then(|data| fs::canonicalize(data).ok())
}

/// Whether Cargo's install list names Ferlie, as `cargo install` and cargo-binstall both record.
fn cargo_installed(home: &Path) -> bool {
    fs::read_to_string(home.join(".crates.toml"))
        .is_ok_and(|list| list.lines().any(|line| line.starts_with("\"ferlie ")))
}

/// Cargo's bin folder, when Cargo installed Ferlie. A standalone copy placed there is not Cargo's.
fn cargo_bin() -> Option<PathBuf> {
    env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")))
        .filter(|home| cargo_installed(home))
        .map(|home| home.join("bin"))
        .and_then(|bin| fs::canonicalize(bin).ok())
}

/// The canonical path of a copy that Ferlie manages itself. `None` for package-managed copies.
fn installation() -> Option<PathBuf> {
    let path = fs::canonicalize(env::current_exe().ok()?).ok()?;
    package_manager(&path, cargo_bin().as_deref(), mise_data().as_deref())
        .is_none()
        .then_some(path)
}

fn updatable() -> bool {
    installed_executable().is_ok_and(|(path, _)| {
        path.parent().is_some_and(|directory| {
            let mut bytes = directory.as_os_str().as_bytes().to_vec();
            bytes.push(0);
            // SAFETY: the path is NUL-terminated and outlives the call.
            unsafe { libc::access(bytes.as_ptr().cast(), libc::W_OK) == 0 }
        })
    })
}

fn installer(version: &str) -> io::Result<(PathBuf, Command)> {
    let (path, target) = installed_executable()?;
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("Cannot determine the installation directory."))?;
    let identity = format!("{}:{}", target.dev(), target.ino());
    let mut installer = Command::new("/bin/sh");
    installer
        .args([
            "-c",
            include_str!("../install.sh"),
            COMMAND,
            "--repo",
            REPOSITORY,
            "--version",
            version,
            "--bin-dir",
        ])
        .arg(directory)
        .arg("--expected-installation")
        .arg(identity);
    Ok((path, installer))
}

pub fn install_latest() -> io::Result<()> {
    Err(installer("latest")?.1.exec())
}

pub fn uninstall() -> io::Result<()> {
    let (path, _) = installed_executable()?;
    fs::remove_file(&path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("Could not remove {} · {error}", path.display()),
        )
    })?;
    println!("Removed {}", path.display());
    Ok(())
}

fn installed_executable() -> io::Result<(PathBuf, fs::Metadata)> {
    let path = env::current_exe()?;
    if let Some(manager) = fs::canonicalize(&path)
        .ok()
        .and_then(|real| package_manager(&real, cargo_bin().as_deref(), mise_data().as_deref()))
    {
        return Err(io::Error::other(format!(
            "{} is managed by {manager}. Use {manager} to update or remove it.",
            path.display()
        )));
    }
    let expected = || {
        io::Error::other(format!(
            "Expected a regular {COMMAND} executable at {}.",
            path.display()
        ))
    };
    if path.file_name() != Some(OsStr::new(COMMAND)) {
        return Err(expected());
    }
    let target = fs::symlink_metadata(&path)?;
    if !target.is_file() {
        return Err(expected());
    }
    #[cfg(target_os = "linux")]
    {
        let running = fs::metadata("/proc/self/exe")?;
        if (target.dev(), target.ino()) != (running.dev(), running.ino()) {
            return Err(io::Error::other(
                "The executable changed on disk. Run the installed command again.",
            ));
        }
    }
    Ok((path, target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_state_only_triggers_a_new_check() {
        assert_eq!(
            State::parse("\u{0}garbage\nchecked=soon\nlatest=9\n"),
            State::default()
        );
        let state = State::parse("checked=100\nattempted=150\nlatest=v9.1.0\nunknown=1\n");
        assert_eq!(state.checked, Some(100));
        assert_eq!(state.attempted, Some(150));
        assert_eq!(State::parse(&state.render()), state);
        assert_eq!(state.newer(), Some("9.1.0"));
        assert_eq!(State::parse("latest=v0.0.1\n").newer(), None);
    }

    #[test]
    fn checks_once_a_day_and_after_clock_changes() {
        let state = State {
            checked: Some(1_000_000),
            ..State::default()
        };
        assert!(State::default().due(5));
        assert!(!state.due(1_000_000 + DAY - 1));
        assert!(state.due(1_000_000 + DAY));
        assert!(state.due(999_999));

        // An interrupted request waits an hour, then retries before the day is over.
        let interrupted = State {
            attempted: Some(1_000_000),
            ..State::default()
        };
        assert!(!interrupted.due(1_000_000 + RETRY - 1));
        assert!(interrupted.due(1_000_000 + RETRY));
        let both = State {
            checked: Some(1_000_000),
            attempted: Some(1_000_000 + DAY),
            ..State::default()
        };
        assert!(!both.due(1_000_000 + DAY + 1));
        assert!(both.due(1_000_000 + DAY + RETRY));
    }

    #[test]
    fn release_tags_must_be_stable_versions() {
        assert_eq!(release_version("v1.20.3"), Some([1, 20, 3]));
        for tag in [
            "1.2.3",
            "v1.2",
            "v1.2.3-rc.1",
            "v01.2.3",
            "v1..3",
            "v1.2.3.4",
        ] {
            assert_eq!(release_version(tag), None, "{tag}");
        }
    }

    #[test]
    fn package_managed_copies_are_left_to_their_manager() {
        let cargo = Path::new("/home/ada/.cargo/bin");
        for (path, manager) in [
            (
                "/opt/homebrew/Cellar/ferlie/0.5.0/bin/ferlie",
                Some("Homebrew"),
            ),
            (
                "/usr/local/Cellar/ferlie/0.5.0/bin/ferlie",
                Some("Homebrew"),
            ),
            ("/home/ada/.cargo/bin/ferlie", Some("Cargo")),
            ("/nix/store/abc-ferlie/bin/ferlie", Some("Nix")),
            (
                "/home/linuxbrew/.linuxbrew/Cellar/ferlie/0.8.1/bin/ferlie",
                Some("Homebrew"),
            ),
            // Regular files in a Homebrew prefix or elsewhere are standalone installs.
            ("/opt/homebrew/bin/ferlie", None),
            ("/usr/local/bin/ferlie", None),
            ("/home/linuxbrew/.linuxbrew/bin/ferlie", None),
            ("/nix/other/bin/ferlie", None),
            (
                "/home/ada/.local/share/mise/installs/github-t7spotter-ferlie/0.8.0/ferlie",
                Some("mise"),
            ),
            ("/usr/bin/ferlie", Some("your system package manager")),
            ("/usr/local/bin/ferlie", None),
            ("/home/ada/.local/bin/ferlie", None),
            ("/usr2/ferlie", None),
        ] {
            assert_eq!(
                package_manager(Path::new(path), Some(cargo), None),
                manager,
                "{path}"
            );
        }
    }

    #[test]
    fn mise_installs_in_a_custom_data_directory_are_left_to_mise() {
        let data = Path::new("/srv/tools/mise-data");
        let tool = Path::new("/srv/tools/mise-data/installs/other/1.0/other");
        assert_eq!(package_manager(tool, None, Some(data)), Some("mise"));
        assert_eq!(package_manager(tool, None, None), None);
        let ferlie = Path::new("/srv/tools/data/installs/github-t7spotter-ferlie/0.8.1/ferlie");
        assert_eq!(package_manager(ferlie, None, None), Some("mise"));
    }

    #[test]
    fn pip_installs_outside_a_virtual_environment_are_left_to_pip() {
        let root = tempfile::tempdir().unwrap();
        let executable = root.path().join(".local/bin/ferlie");
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        let packages = root.path().join(".local/lib/python3.12/site-packages");
        fs::create_dir_all(packages.join("other-1.0.dist-info")).unwrap();
        assert_eq!(package_manager(&executable, None, None), None);
        fs::create_dir(packages.join("ferlie-0.8.0.dist-info")).unwrap();
        assert_eq!(
            package_manager(&executable, None, None),
            Some("your Python package manager")
        );
    }

    #[test]
    fn standalone_copies_in_a_virtual_environment_are_not_pips() {
        let root = tempfile::tempdir().unwrap();
        let venv = root.path().join("venv");
        fs::create_dir_all(venv.join("bin")).unwrap();
        fs::create_dir_all(venv.join("lib/python3.12/site-packages")).unwrap();
        fs::write(venv.join("pyvenv.cfg"), "home = /usr/bin\n").unwrap();
        let executable = venv.join("bin/ferlie");
        assert_eq!(package_manager(&executable, None, None), None);
        fs::create_dir(venv.join("lib/python3.12/site-packages/ferlie-0.8.1.dist-info")).unwrap();
        assert_eq!(
            package_manager(&executable, None, None),
            Some("your Python package manager")
        );
    }

    #[test]
    fn only_cargo_installs_count_as_cargos() {
        let home = tempfile::tempdir().unwrap();
        assert!(!cargo_installed(home.path()));
        let record = |list: &str| fs::write(home.path().join(".crates.toml"), list).unwrap();
        record("[v1]\n\"bat 0.24.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"bat\"]\n");
        assert!(!cargo_installed(home.path()));
        record("[v1]\n\"ferlie 0.8.1 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"ferlie\"]\n");
        assert!(cargo_installed(home.path()));
    }
}
