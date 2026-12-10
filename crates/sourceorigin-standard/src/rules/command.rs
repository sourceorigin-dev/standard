//! `cargo xtask standard`'s command line, which [`run`] parses and runs.

use std::path::Path;
use std::process::ExitCode;

use super::Error;
use crate::noun::Noun;

/// What `cargo xtask standard` takes.
const USAGE: &str =
    "usage: cargo xtask standard [--fix | report | rules | skills | msrv [cargo check options]]";

/// Why `cargo xtask standard` couldn't run.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The arguments aren't one of the forms [`run`] takes.
    #[error("unexpected argument `{0}`; {USAGE}")]
    Usage(String),
    /// Checking, fixing, reporting or syncing the skills failed.
    #[error("{task}")]
    Rules {
        /// What it was doing, such as "check the repository".
        task: &'static str,
        /// Why it failed.
        #[source]
        source: Error,
    },
    /// The report couldn't be printed as JSON.
    #[error("print the report as JSON")]
    Json(#[from] serde_json::Error),
}

/// A form of `cargo xtask standard`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    /// Checks the rules, first making their mechanical fixes if `fix`.
    Check {
        /// Whether `--fix` was passed.
        fix: bool,
    },
    /// Prints [`super::report`] as JSON.
    Report,
    /// Prints [`super::describe`].
    Rules,
    /// Runs [`super::sync_skills`].
    Skills,
    /// Checks the published crates with the Rust `rust-version` promises,
    /// passing these options on to `cargo check`.
    Msrv(Vec<String>),
    /// Prints the usage.
    Help,
}

impl Command {
    /// Parses the arguments after `standard`.
    fn parse<I: IntoIterator<Item: AsRef<str>>>(args: I) -> Result<Self, RunError> {
        let mut args = args.into_iter();
        let command = match args.next().as_ref().map(AsRef::as_ref) {
            None => Self::Check { fix: false },
            Some("--fix") => Self::Check { fix: true },
            Some("report") => Self::Report,
            Some("rules") => Self::Rules,
            Some("skills") => Self::Skills,
            Some("msrv") => {
                return Ok(Self::Msrv(
                    args.map(|arg| arg.as_ref().to_owned()).collect(),
                ));
            }
            Some("help" | "--help" | "-h") => Self::Help,
            Some(other) => return Err(RunError::Usage(other.to_owned())),
        };
        match args.next() {
            Some(extra) => Err(RunError::Usage(extra.as_ref().to_owned())),
            None => Ok(command),
        }
    }

    /// Runs on the repository at `root`, printing what it finds or changes.
    fn run(self, root: &Path) -> Result<ExitCode, RunError> {
        let rules = |task| move |source| RunError::Rules { task, source };
        match self {
            Self::Check { fix } => {
                if fix {
                    for fixed in super::fix(root).map_err(rules("fix the repository"))? {
                        println!("fixed {fixed}");
                    }
                }
                let violations = super::check(root)
                    .map_err(rules("check the repository against the standard"))?;
                for violation in &violations {
                    eprintln!("{violation}");
                }
                if !violations.is_empty() {
                    eprintln!(
                        "{} of the standard; `cargo xtask standard rules` lists the rules",
                        Noun {
                            one: "violation",
                            many: "violations",
                        }
                        .count(violations.len())
                    );
                    return Ok(ExitCode::FAILURE);
                }
            }
            Self::Report => {
                let report = super::report(root).map_err(rules("report on the repository"))?;
                println!("{}", report.to_json()?);
            }
            Self::Rules => print!("{}", super::describe()),
            Self::Skills => {
                for synced in super::sync_skills(root).map_err(rules("sync the skills"))? {
                    println!("synced {synced}");
                }
            }
            Self::Msrv(args) => {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                return super::check_msrv(root, &args).map_err(rules(
                    "check the published crates with their `rust-version`",
                ));
            }
            Self::Help => println!("{USAGE}"),
        }
        Ok(ExitCode::SUCCESS)
    }
}

/// Runs `cargo xtask standard` on the repository at `root`, given the
/// arguments after `standard`, as an xtask gets them: none checks the rules
/// and prints each violation, `--fix` first makes their mechanical fixes,
/// `report` prints the report as JSON, `rules` lists the rules, `skills`
/// syncs the skills, `msrv` runs [`super::check_msrv`] with the arguments
/// after it, and `--help`, `-h` or `help` prints the usage. Returns [`ExitCode::FAILURE`]
/// when a rule is violated or a check fails.
///
/// # Errors
///
/// When the arguments are none of those forms, or the repository can't be
/// read or written.
pub fn run<I: IntoIterator<Item: AsRef<str>>>(root: &Path, args: I) -> Result<ExitCode, RunError> {
    Command::parse(args)?.run(root)
}

#[cfg(test)]
mod tests {
    use super::{Command, RunError};

    #[test]
    fn parses_each_form_and_rejects_the_rest() {
        let parse = |args: &[&str]| Command::parse(args);
        for (args, command) in [
            (&[][..], Command::Check { fix: false }),
            (&["--fix"], Command::Check { fix: true }),
            (&["report"], Command::Report),
            (&["rules"], Command::Rules),
            (&["skills"], Command::Skills),
            (&["msrv"], Command::Msrv(Vec::new())),
            (
                &["msrv", "--all-features"],
                Command::Msrv(vec!["--all-features".to_owned()]),
            ),
            (&["--help"], Command::Help),
            (&["-h"], Command::Help),
            (&["help"], Command::Help),
        ] {
            assert_eq!(parse(args).ok(), Some(command), "{args:?}");
        }
        for args in [&["--fixx"][..], &["rules", "--fix"], &["skills", "extra"]] {
            assert!(
                matches!(parse(args), Err(RunError::Usage(_))),
                "{args:?} is rejected"
            );
        }
    }
}
