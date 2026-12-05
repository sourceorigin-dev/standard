//! The repository a check runs in, and the commands it runs there.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::string::FromUtf8Error;

/// A command a check ran that failed.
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
    #[error("`{command}` failed ({status}): {stderr}")]
    Failed {
        /// The command line.
        command: String,
        /// How it exited.
        status: ExitStatus,
        /// What it printed on standard error.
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

/// The root of the repository a check runs in, which is also its Cargo
/// workspace's root.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Workspace<'a> {
    root: &'a Path,
}

impl<'a> Workspace<'a> {
    pub(crate) fn new(root: &'a Path) -> Self {
        Self { root }
    }

    /// `program`, run from the root without the package variables
    /// `cargo run` gave the xtask. Build scripts such as ring's track
    /// `CARGO_MANIFEST_DIR`, so passing the xtask's on to cargo, directly or
    /// through `just`, would make every nested build, and the next ordinary
    /// one, recompile them and their dependents.
    #[cfg_attr(
        dylint_lib = "standard_lints",
        expect(
            string_literal_logic,
            reason = "names Cargo's environment variables, which are strings"
        )
    )]
    pub(crate) fn command(self, program: &str) -> Command {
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

    /// The files git tracks or would track, from the root, matching any of
    /// `pathspecs`, such as `*.rs`.
    pub(crate) fn files(self, pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        self.listed(&["--cached", "--others", "--exclude-standard"], pathspecs)
    }

    /// The files git tracks, from the root, matching any of `pathspecs`:
    /// those a deletion can be undone for.
    pub(crate) fn tracked(self, pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        self.listed(&["--cached"], pathspecs)
    }

    /// The files git tracks whose working copy differs from what it holds,
    /// from the root, matching any of `pathspecs`: deleting one would lose
    /// the change.
    pub(crate) fn modified(self, pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        self.listed(&["--modified"], pathspecs)
    }

    /// The files `git ls-files` lists with `which`, such as `--cached`,
    /// matching any of `pathspecs`.
    fn listed(self, which: &[&str], pathspecs: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        let mut args = vec!["ls-files"];
        args.extend(which);
        args.extend(["-z", "--"]);
        args.extend(pathspecs);
        self.git_paths(&args)
    }

    /// The paths `git` prints from the root with `args`, which hold `-z`
    /// to separate them with NUL, or a [`CommandError`] when git doesn't
    /// start, fails or prints something other than UTF-8.
    pub(crate) fn git_paths(self, args: &[&str]) -> Result<BTreeSet<String>, CommandError> {
        Ok(self
            .output("git", args)?
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// Those of `paths` that `.gitattributes` gives `attribute`, set or
    /// `true`. Unlike an `attr` pathspec, it reads untracked files too.
    #[cfg_attr(
        dylint_lib = "standard_lints",
        expect(
            string_literal_logic,
            reason = "reads `git check-attr` values, which it prints as text"
        )
    )]
    pub(crate) fn with_attribute<'p>(
        self,
        attribute: &str,
        paths: &'p BTreeSet<String>,
    ) -> Result<BTreeSet<&'p str>, CommandError> {
        if paths.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut args = vec!["check-attr", "-z", attribute, "--"];
        args.extend(paths.iter().map(String::as_str));
        let output = self.output("git", &args)?;
        let fields: Vec<&str> = output.split('\0').collect();
        Ok(fields
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|[_, _, value]| matches!(*value, "set" | "true"))
            .filter_map(|[path, _, _]| paths.get(*path).map(String::as_str))
            .collect())
    }

    /// Runs `program` with `args` from the root, and returns what it printed.
    pub(crate) fn output(self, program: &str, args: &[&str]) -> Result<String, CommandError> {
        let command = [program]
            .iter()
            .chain(args)
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let output = self
            .command(program)
            .args(args)
            .output()
            .map_err(|source| CommandError::Start {
                command: command.clone(),
                source,
            })?;
        if !output.status.success() {
            return Err(CommandError::Failed {
                command,
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }
        String::from_utf8(output.stdout).map_err(|source| CommandError::Utf8 { command, source })
    }
}
