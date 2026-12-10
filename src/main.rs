mod app;
mod appearance;
mod clipboard;
mod config;
mod disk;
mod document;
mod layout;
mod search;
mod syntax;
mod terminal;
mod ui;

use config::COMMAND;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, IsTerminal},
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::PathBuf,
    process::{Command, ExitCode},
};

#[derive(Debug, PartialEq, Eq)]
enum Launch {
    Help,
    Version,
    Update,
    Uninstall,
    Edit {
        paths: Vec<PathBuf>,
        position: Option<(usize, usize)>,
    },
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Launch, String> {
    let mut paths = Vec::new();
    let mut position = None;
    let mut literal = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str().filter(|_| !literal) {
            Some("--") => literal = true,
            Some("-h" | "--help") => return Ok(Launch::Help),
            Some("-V" | "--version") => return Ok(Launch::Version),
            Some(option @ ("--update" | "--uninstall")) => {
                if paths.is_empty() && position.is_none() && args.next().is_none() {
                    return Ok(if option == "--update" {
                        Launch::Update
                    } else {
                        Launch::Uninstall
                    });
                }
                return Err(format!("Use {COMMAND} {option} by itself."));
            }
            Some(value) if value.starts_with('+') && paths.is_empty() && position.is_none() => {
                let (line, column) = value[1..].split_once(':').unwrap_or((&value[1..], "1"));
                position = line
                    .parse()
                    .ok()
                    .zip(column.parse().ok())
                    .filter(|&(line, column)| line > 0 && column > 0);
                if position.is_none() {
                    return Err("Use +LINE or +LINE:COLUMN with positive numbers.".into());
                }
            }
            Some(value) if value.starts_with('-') => {
                return Err(format!(
                    "Unknown option {value:?}. Use -- before a filename beginning with '-'."
                ));
            }
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if position.is_some() && paths.is_empty() {
        return Err("A starting position needs a filename.".into());
    }
    Ok(Launch::Edit { paths, position })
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

fn update() -> io::Result<()> {
    let (path, target) = installed_executable()?;
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("Cannot determine the installation directory."))?;
    let identity = format!("{}:{}", target.dev(), target.ino());
    Err(Command::new("/bin/sh")
        .args([
            "-c",
            include_str!("../install.sh"),
            COMMAND,
            "--repo",
            "t7spotter/ferlie",
            "--bin-dir",
        ])
        .arg(directory)
        .arg("--expected-installation")
        .arg(identity)
        .exec())
}

fn uninstall() -> io::Result<()> {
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

fn main() -> ExitCode {
    let result = match parse(env::args_os().skip(1)) {
        Ok(Launch::Help) => {
            println!("{COMMAND} — terminal text editor\n\nUsage: {COMMAND} [+LINE[:COLUMN]] [--] [FILE …]\n       {COMMAND} --help | --version | --update | --uninstall\n\nLine and column start at 1. F1 opens help inside the editor.\n--update installs the latest GitHub release in place.\n--uninstall removes this executable and keeps configuration and recovery drafts.");
            return ExitCode::SUCCESS;
        }
        Ok(Launch::Version) => {
            println!("{COMMAND} {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Launch::Update) => update().map_err(Into::into),
        Ok(Launch::Uninstall) => uninstall().map_err(Into::into),
        Ok(Launch::Edit { paths, position }) => {
            if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
                Err("An interactive terminal is required. Use ssh -t for a remote command.".into())
            } else {
                app::App::new(paths, position).and_then(terminal::run)
            }
        }
        Err(error) => Err(error.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{COMMAND}: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_positions_and_literal_paths() {
        let args = ["+12:3", "--", "-note"].map(OsString::from);
        assert_eq!(
            parse(args),
            Ok(Launch::Edit {
                paths: vec![PathBuf::from("-note")],
                position: Some((12, 3)),
            })
        );
        assert!(parse(["+0", "note"].map(OsString::from)).is_err());
    }

    #[test]
    fn installation_commands_require_a_standalone_flag() {
        for (flag, command) in [
            ("--update", Launch::Update),
            ("--uninstall", Launch::Uninstall),
        ] {
            assert_eq!(parse([OsString::from(flag)]), Ok(command));
            for args in [[flag, "notes"], ["notes", flag], ["+2", flag]] {
                assert!(parse(args.map(OsString::from)).is_err());
            }
            assert_eq!(
                parse(["--", flag].map(OsString::from)),
                Ok(Launch::Edit {
                    paths: vec![PathBuf::from(flag)],
                    position: None,
                })
            );
        }
    }
}
