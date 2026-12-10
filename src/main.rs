mod app;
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
use std::{env, ffi::OsString, io::IsTerminal, path::PathBuf, process::ExitCode};

#[derive(Debug, PartialEq, Eq)]
enum Launch {
    Help,
    Version,
    Edit {
        paths: Vec<PathBuf>,
        position: Option<(usize, usize)>,
    },
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Launch, String> {
    let mut paths = Vec::new();
    let mut position = None;
    let mut literal = false;
    for arg in args {
        match arg.to_str().filter(|_| !literal) {
            Some("--") => literal = true,
            Some("-h" | "--help") => return Ok(Launch::Help),
            Some("-V" | "--version") => return Ok(Launch::Version),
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
    let result = match parse(env::args_os().skip(1)) {
        Ok(Launch::Help) => {
            println!("{COMMAND} — terminal text editor\n\nUsage: {COMMAND} [+LINE[:COLUMN]] [--] [FILE …]\n       {COMMAND} --help | --version\n\nLine and column start at 1. F1 opens help inside the editor.");
            return ExitCode::SUCCESS;
        }
        Ok(Launch::Version) => {
            println!("{COMMAND} {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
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
}
