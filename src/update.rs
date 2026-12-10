use crate::config::COMMAND;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
};

const REPOSITORY: &str = "t7spotter/ferlie";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const RESTARTED_VERSION: &str = "FERLIE_RESTARTED_VERSION";
const CHECK_UNAVAILABLE: &str = "Update check unavailable";
const UPDATE_LATER: &str = "Update anytime with ferlie --update";

pub fn check_on_startup(args: &[OsString]) -> Option<&'static str> {
    if env::var_os(RESTARTED_VERSION).as_deref() == Some(OsStr::new(VERSION)) {
        env::remove_var(RESTARTED_VERSION);
        return None;
    }
    let (tag, newer) = match latest_release() {
        Some(release) => release,
        None => return Some(CHECK_UNAVAILABLE),
    };
    if !newer {
        return None;
    }
    match ask_to_update(&tag) {
        Ok(true) => Some(install_and_restart(&tag, args)),
        Ok(false) => Some(UPDATE_LATER),
        Err(_) => Some("Update prompt unavailable · run ferlie --update"),
    }
}

fn latest_release() -> Option<(String, bool)> {
    let releases = format!("https://github.com/{REPOSITORY}/releases");
    let result = Command::new("curl")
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
            "2",
            "--max-redirs",
            "3",
            "--output",
            "/dev/null",
            "--write-out",
            "%{url_effective}",
        ])
        .arg(format!("{releases}/latest"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    let url = std::str::from_utf8(&result.stdout).ok()?.trim();
    let tag = url.strip_prefix(&format!("{releases}/tag/"))?;
    let remote = stable_version(tag.strip_prefix('v')?)?;
    let current = [
        env!("CARGO_PKG_VERSION_MAJOR").parse().ok()?,
        env!("CARGO_PKG_VERSION_MINOR").parse().ok()?,
        env!("CARGO_PKG_VERSION_PATCH").parse().ok()?,
    ];
    let newer =
        remote > current || (remote == current && !env!("CARGO_PKG_VERSION_PRE").is_empty());
    Some((tag.to_owned(), newer))
}

fn stable_version(text: &str) -> Option<[u64; 3]> {
    let mut numbers = text.split('.');
    let mut version = [0; 3];
    for part in &mut version {
        let digits = numbers.next()?;
        if !digits.bytes().all(|byte| byte.is_ascii_digit())
            || (digits.len() > 1 && digits.starts_with('0'))
        {
            return None;
        }
        *part = digits.parse().ok()?;
    }
    numbers.next().is_none().then_some(version)
}

fn ask_to_update(tag: &str) -> io::Result<bool> {
    let mut stdout = io::stdout();
    writeln!(
        stdout,
        "Ferlie {tag} is available (installed version {VERSION})."
    )?;
    let mut answer = String::new();
    loop {
        write!(stdout, "Update now? [y/N] ")?;
        stdout.flush()?;
        answer.clear();
        io::stdin().read_line(&mut answer)?;
        match answer.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "n" | "no" | "" => return Ok(false),
            _ => writeln!(stdout, "Enter Y to update or N to continue.")?,
        }
    }
}

fn install_and_restart(tag: &str, args: &[OsString]) -> &'static str {
    let path = match install_release(tag) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("{COMMAND}: {error}");
            return "Update failed · retry with ferlie --update";
        }
    };
    let error = Command::new(path)
        .args(args)
        .env(RESTARTED_VERSION, tag.trim_start_matches('v'))
        .exec();
    eprintln!("{COMMAND}: Could not restart after installing {tag} · {error}");
    "Update installed · reopen Ferlie to use it"
}

fn install_release(tag: &str) -> io::Result<PathBuf> {
    let (path, mut installer) = installer(tag)?;
    let status = installer.status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "Update installer exited with {status}."
        )));
    }
    Ok(path)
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
