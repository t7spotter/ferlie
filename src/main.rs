mod app;
mod appearance;
mod clipboard;
mod config;
mod disk;
mod document;
mod layout;
mod path_completion;
mod search;
mod syntax;
mod terminal;
mod ui;
mod update;

use config::COMMAND;
use std::{
    env,
    ffi::OsString,
    io::{IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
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

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match parse(args.iter().cloned()) {
        Ok(Launch::Help) => {
            println!("{COMMAND} — terminal text editor\n\nUsage: {COMMAND} [+LINE[:COLUMN]] [--] [FILE …]\n       {COMMAND} --help | --version | --update | --uninstall\n\nLine and column start at 1. F1 opens help inside the editor.\n--update installs the latest GitHub release in place.\n--uninstall removes this executable and keeps configuration and recovery drafts.");
            return ExitCode::SUCCESS;
        }
        Ok(Launch::Version) => {
            println!("{COMMAND} {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Launch::Update) => update::install_latest().map_err(Into::into),
        Ok(Launch::Uninstall) => update::uninstall().map_err(Into::into),
        Ok(Launch::Edit { paths, position }) => {
            if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
                Err("An interactive terminal is required. Use ssh -t for a remote command.".into())
            } else {
                let notice = update::check_on_startup(&args);
                app::App::new(paths, position).and_then(|mut app| {
                    if let Some(notice) = notice {
                        app.status = Some(match app.status {
                            Some(status) => format!("{notice} · {status}"),
                            None => notice.to_owned(),
                        });
                    }
                    terminal::run(app)
                })
            }
        }
        Err(error) => Err(error.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // The terminal may already be gone after a hangup. Drafts are saved by now.
            let _ = writeln!(std::io::stderr(), "{COMMAND}: {error}");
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
