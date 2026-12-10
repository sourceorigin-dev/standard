//! The repository a check or an xtask task runs in, and the commands it runs
//! there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::string::FromUtf8Error;

use serde::de::DeserializeOwned;

use crate::MetadataError;
use crate::metadata::Metadata;

/// The justfile, from the repository's root.
pub(crate) const JUSTFILE: &str = "justfile";

/// A command that failed, from [`CommandExt`] or a check.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    /// It didn't start, as when the program isn't installed.
    #[error("run `{command}`")]
    Start {
        /// The command line.
        command: String,
        /// Why it didn't start.
        #[source]
        source: std::io::Error,
    },
    /// It exited unsuccessfully.
    #[error("`{command}` failed ({status}){}", if stderr.is_empty() { String::new() } else { format!(": {stderr}") })]
    Failed {
        /// The command line.
        command: String,
        /// How it exited.
        status: ExitStatus,
        /// What it printed on standard error, empty when it printed to the
        /// terminal.
        stderr: String,
    },
    /// It printed something other than UTF-8.
    #[error("`{command}` printed something other than UTF-8")]
    Utf8 {
        /// The command line.
        command: String,
        /// Where the output stopped being UTF-8.
        #[source]
        source: FromUtf8Error,
    },
}

/// Why `just --dump --dump-format json` couldn't describe the justfile.
#[derive(Debug, thiserror::Error)]
pub enum JustDumpError {
    /// `just` didn't start, failed, or printed something other than UTF-8.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// The JSON `just` printed doesn't fit what the check reads, as when a
    /// `just` release changes the dump's format.
    #[error("read the justfile from `just --dump --dump-format json`")]
    Json {
        /// Where and why the JSON doesn't fit.
        #[source]
        source: serde_json::Error,
    },
}

/// Runs a [`Command`] to completion, failing with a [`CommandError`] that
/// names it when it doesn't start or exits unsuccessfully.
///
/// ```no_run
/// use sourceorigin_standard::CommandExt;
///
/// let workspace = sourceorigin_standard::workspace!();
/// let head = workspace.command("git").args(["rev-parse", "HEAD"]).read()?;
/// workspace.command("cargo").args(["build", "--locked", "--release"]).run()?;
/// # Ok::<(), sourceorigin_standard::CommandError>(())
/// ```
pub trait CommandExt {
    /// Runs it with the terminal's standard streams.
    ///
    /// # Errors
    ///
    /// [`CommandError::Start`] or [`CommandError::Failed`], whose `stderr`
    /// is empty.
    fn run(&mut self) -> Result<(), CommandError>;

    /// Runs it and returns its standard output without trailing whitespace;
    /// its standard error goes in a failure.
    ///
    /// # Errors
    ///
    /// Any [`CommandError`].
    fn read(&mut self) -> Result<String, CommandError>;
}

impl CommandExt for Command {
    fn run(&mut self) -> Result<(), CommandError> {
        let status = self.status().map_err(|source| CommandError::Start {
            command: line(self),
            source,
        })?;
        if !status.success() {
            return Err(CommandError::Failed {
                command: line(self),
                status,
                stderr: String::new(),
            });
        }
        Ok(())
    }

    fn read(&mut self) -> Result<String, CommandError> {
        let output = self.output().map_err(|source| CommandError::Start {
            command: line(self),
            source,
        })?;
        if !output.status.success() {
            return Err(CommandError::Failed {
                command: line(self),
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }
        let mut stdout = String::from_utf8(output.stdout).map_err(|source| CommandError::Utf8 {
            command: line(self),
            source,
        })?;
        stdout.truncate(stdout.trim_end().len());
        Ok(stdout)
    }
}

/// `command`'s program and arguments, as a shell runs them: joined by
/// spaces, each holding anything but letters, digits and `-_./:=@%+,` in
/// single quotes.
pub(crate) fn line(command: &Command) -> String {
    std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|part| {
            let part = part.to_string_lossy();
            if !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c))
            {
                part.into_owned()
            } else {
                format!("'{}'", part.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The xtask's [`Workspace`]: the root of the repository whose
/// `tools/xtask` crate invokes it, as the `layout` rule places it.
///
/// ```no_run
/// let workspace: sourceorigin_standard::Workspace<'static> = sourceorigin_standard::workspace!();
/// ```
#[macro_export]
macro_rules! workspace {
    () => {
        $crate::Workspace::of_xtask(env!("CARGO_MANIFEST_DIR"))
    };
}

/// The root of the repository a check or task runs in, which is also its
/// Cargo workspace's root. An xtask names its own with [`workspace!`].
#[derive(Clone, Copy, Debug)]
pub struct Workspace<'a> {
    root: &'a Path,
}

impl<'a> Workspace<'a> {
    /// The workspace whose root is `root`.
    #[must_use]
    pub const fn new(root: &'a Path) -> Self {
        Self { root }
    }

    /// The workspace two directories above `manifest_dir`, an xtask's
    /// `CARGO_MANIFEST_DIR` at `tools/xtask`, or `manifest_dir` itself when
    /// it has fewer parents. Its path holds no `..`, so it compares equal to
    /// the paths git prints. [`workspace!`] calls it.
    #[must_use]
    pub fn of_xtask(manifest_dir: &'a str) -> Self {
        let manifest_dir = Path::new(manifest_dir);
        Self::new(manifest_dir.ancestors().nth(2).unwrap_or(manifest_dir))
    }

    /// Its root, which [`rules::run`](crate::rules::run) and
    /// [`Ci::run`](crate::check_changed::Ci::run) take.
    #[must_use]
    pub const fn root(self) -> &'a Path {
        self.root
    }

    /// `program`, run from the root without the package variables
    /// `cargo run` gave the xtask, such as `CARGO_MANIFEST_DIR`: build
    /// scripts that track them would make every nested build, and the next
    /// ordinary one, recompile. Run it with [`CommandExt`].
    #[must_use]
    pub fn command(self, program: &str) -> Command {
        let mut command = Command::new(program);
        command.current_dir(self.root);
        for (key, _) in std::env::vars_os() {
            if key.to_str().is_some_and(|key| {
                key.starts_with("CARGO_PKG_")
                    || matches!(
                        key,
                        "CARGO_MANIFEST_DIR"
                            | "CARGO_MANIFEST_PATH"
                            | "CARGO_CRATE_NAME"
                            | "CARGO_BIN_NAME"
                            | "CARGO_PRIMARY_PACKAGE"
                    )
            }) {
                command.env_remove(key);
            }
        }
        command
    }

    /// The directory Cargo builds into, as `cargo metadata` names it: `target`
    /// under the root unless `CARGO_TARGET_DIR` or a Cargo configuration
    /// moves it.
    ///
    /// # Errors
    ///
    /// When `cargo metadata` fails or prints something unexpected.
    pub fn target_dir(self) -> Result<PathBuf, MetadataError> {
        Ok(Metadata::load(self)?.target_directory)
    }

    /// The files git tracks or would track, from the root, matching any of
    /// `pathspecs`, such as `*.rs`, except those deleted from the working
    /// tree, as `git status` shows them.
    pub(crate) fn files(self, pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        let listed = self.listed(
            &["ls-files", "--cached", "--others", "--exclude-standard"],
            pathspecs,
        )?;
        let deleted = self.listed(&["diff-files", "--name-only", "--diff-filter=D"], pathspecs)?;
        Ok(&listed - &deleted)
    }

    /// The files git tracks, from the root, matching any of `pathspecs`:
    /// those a deletion can be undone for.
    pub(crate) fn tracked(self, pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        self.listed(&["ls-files", "--cached"], pathspecs)
    }

    /// The files git tracks whose working copy differs from what it holds,
    /// from the root, matching any of `pathspecs`: deleting one would lose
    /// the change.
    pub(crate) fn modified(self, pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        self.listed(&["ls-files", "--modified"], pathspecs)
    }

    /// The paths the git subcommand `which` lists, with its flags, such as
    /// `ls-files --cached`, matching any of `pathspecs`.
    fn listed(self, which: &[&str], pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        let mut args = which.to_vec();
        args.extend(["-z", "--"]);
        args.extend(pathspecs);
        self.git_paths(&args)
    }

    /// The paths `git` prints from the root with `args`, which hold `-z`
    /// to separate them with NUL, or a [`CommandError`] when git doesn't
    /// start, fails or prints something other than UTF-8.
    pub(crate) fn git_paths(self, args: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        Ok(self
            .command("git")
            .args(args)
            .read()?
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// Each of `paths`, tracked or not, with how `.gitattributes` gives it
    /// `linguist-generated`. Fails when `git check-attr` does.
    pub(crate) fn linguist_generated(
        self,
        paths: &BTreeSet<String>,
    ) -> Result<BTreeMap<&str, Generated>, CommandError> {
        if paths.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut args = vec!["check-attr", "-z", "linguist-generated", "--"];
        args.extend(paths.iter().map(String::as_str));
        let output = self.command("git").args(&args).read()?;
        let fields: Vec<&str> = output.split('\0').collect();
        Ok(fields
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|[path, _, value]| {
                let state = match *value {
                    "unspecified" => Generated::Unspecified,
                    "unset" | "false" => Generated::Unset,
                    _ => Generated::Set,
                };
                Some((paths.get(*path)?.as_str(), state))
            })
            .collect())
    }

    /// Runs `program` with `args` and the variables `env` from the root,
    /// its output going to the terminal, and returns whether it succeeded.
    pub(crate) fn status(
        self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Result<bool, CommandError> {
        let mut command = self.command(program);
        command.args(args).envs(env.iter().copied());
        let status = command.status().map_err(|source| CommandError::Start {
            command: line(&command),
            source,
        })?;
        Ok(status.success())
    }

    /// Runs `program` with `args` from the root, and returns whether it
    /// succeeded, with what it printed on standard output and error.
    pub(crate) fn transcript(
        self,
        program: &str,
        args: &[&str],
    ) -> Result<(bool, String), CommandError> {
        let mut command = self.command(program);
        command.args(args);
        let output = command.output().map_err(|source| CommandError::Start {
            command: line(&command),
            source,
        })?;
        let printed = [output.stdout, output.stderr]
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .concat();
        Ok((output.status.success(), printed))
    }

    /// Runs `program` with `args` and the variables `env` from the root, and
    /// returns what it printed.
    pub(crate) fn output_with(
        self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
    ) -> Result<String, CommandError> {
        self.command(program)
            .args(args)
            .envs(env.iter().copied())
            .read()
    }

    /// The justfile at the root, as `just --dump --dump-format json`
    /// describes it, read as `T`: `None` when there is no justfile.
    /// [`JustDumpError::Command`] when `just` fails, and
    /// [`JustDumpError::Json`] when its JSON doesn't fit `T`.
    pub(crate) fn just_dump<T: DeserializeOwned>(self) -> Result<Option<T>, JustDumpError> {
        if !self.root.join(JUSTFILE).is_file() {
            return Ok(None);
        }
        let json = self
            .command("just")
            .args(["--dump", "--dump-format", "json"])
            .read()?;
        serde_json::from_str(&json)
            .map(Some)
            .map_err(|source| JustDumpError::Json { source })
    }
}

/// How `.gitattributes` gives a path `linguist-generated`, as GitHub's
/// Linguist reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Generated {
    /// Set, or given any value but `false`.
    Set,
    /// Unset, as `-linguist-generated` does, or given `false`.
    Unset,
    /// Not given.
    Unspecified,
}
