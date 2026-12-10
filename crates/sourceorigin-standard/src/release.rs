//! The steps the repositories' `cargo xtask release` and `publish` share:
//! the version, the clean-tree guard, the annotated tag and the milestone.
//! Each repository orders them, and adds its own, in its xtask.

use std::fmt;
use std::num::ParseIntError;
use std::process::Command;
use std::str::FromStr;

use crate::CommandError;
use crate::workspace::{CommandExt as _, Workspace, line};

/// A release version, `major.minor.patch`, such as `0.2.0`, without a
/// pre-release or build: parse it with [`str::parse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    /// The major version.
    pub major: u64,
    /// The minor version.
    pub minor: u64,
    /// The patch version.
    pub patch: u64,
}

/// Text that isn't a [`Version`].
#[derive(Debug, thiserror::Error)]
#[error("`{text}` isn't a version: major.minor.patch, such as 0.2.0")]
pub struct VersionError {
    /// The text.
    pub text: String,
}

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, VersionError> {
        let mut parts = text.split('.').map(str::parse::<u64>);
        let (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch)), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(VersionError {
                text: text.to_owned(),
            });
        };
        Ok(Self {
            major,
            minor,
            patch,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Version {
    /// `v<version>`, its tag, such as `v0.2.1`.
    #[must_use]
    pub fn tag(self) -> String {
        format!("v{self}")
    }

    /// `v<major>.<minor>`, its GitHub milestone, such as `v0.2`.
    #[must_use]
    pub fn milestone(self) -> String {
        format!("v{}.{}", self.major, self.minor)
    }
}

/// Why a step of a release failed.
#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    /// A command failed.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// The working tree has uncommitted changes, which `git status` lists.
    #[error("the working tree has uncommitted changes:\n{0}")]
    Dirty(String),
    /// `gh api` named a milestone by something other than a number.
    #[error("GitHub's milestone `{number}` isn't a number")]
    Milestone {
        /// What `gh api` printed.
        number: String,
        /// Why it isn't a number.
        #[source]
        source: ParseIntError,
    },
}

/// The steps of a release or publish of a workspace, from its root. In a
/// dry run, each step that changes anything outside the checkout only
/// prints its command.
#[derive(Clone, Copy, Debug)]
pub struct Release<'a> {
    workspace: Workspace<'a>,
    dry_run: bool,
}

impl<'a> Release<'a> {
    /// The steps of a release of `workspace`, which only print what they
    /// would change when `dry_run`.
    #[must_use]
    pub const fn new(workspace: Workspace<'a>, dry_run: bool) -> Self {
        Self { workspace, dry_run }
    }

    /// Prints `command` and runs it, or only prints it in a dry run, quoted
    /// as a shell takes it, so it can be run by hand.
    ///
    /// # Errors
    ///
    /// When it doesn't start or exits unsuccessfully.
    pub fn step(self, command: &mut Command) -> Result<(), CommandError> {
        if self.dry_run {
            println!("would run: {}", line(command));
            return Ok(());
        }
        println!("running: {}", line(command));
        command.run()
    }

    /// Fails unless the working tree is clean, untracked files included.
    ///
    /// # Errors
    ///
    /// [`ReleaseError::Dirty`], listing the changes, or when git fails.
    pub fn check_clean(self) -> Result<(), ReleaseError> {
        let changes = self
            .workspace
            .command("git")
            .args(["status", "--porcelain", "--untracked-files=all"])
            .read()?;
        if changes.is_empty() {
            Ok(())
        } else {
            Err(ReleaseError::Dirty(changes))
        }
    }

    /// Tags `HEAD` `v<version>`, annotated with `title`, such as
    /// `SourceOrigin 0.2.0`, and pushes the tag to `origin`, as steps.
    ///
    /// # Errors
    ///
    /// When git fails.
    pub fn tag(self, version: Version, title: &str) -> Result<(), CommandError> {
        let tag = version.tag();
        self.step(self.workspace.command("git").args([
            "tag",
            "--annotate",
            &tag,
            "--message",
            title,
        ]))?;
        self.step(self.workspace.command("git").args(["push", "origin", &tag]))
    }

    /// Closes the open GitHub milestone of `version`'s minor version, such
    /// as `v0.2`, with `gh`, as a step, or prints that none is open, as for
    /// a patch release.
    ///
    /// # Errors
    ///
    /// When `gh` fails or names the milestone by something other than a
    /// number.
    pub fn close_milestone(self, version: Version) -> Result<(), ReleaseError> {
        let title = version.milestone();
        let number = self
            .workspace
            .command("gh")
            .args(["api", "--paginate", "repos/{owner}/{repo}/milestones"])
            .args([
                "--jq",
                &format!(".[] | select(.title == \"{title}\") | .number"),
            ])
            .read()?;
        if number.is_empty() {
            println!("no open GitHub milestone named {title} to close");
            return Ok(());
        }
        let number: u64 = number
            .parse()
            .map_err(|source| ReleaseError::Milestone { number, source })?;
        self.step(self.workspace.command("gh").args([
            "api",
            "--method",
            "PATCH",
            "--silent",
            &format!("repos/{{owner}}/{{repo}}/milestones/{number}"),
            "--field",
            "state=closed",
        ]))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Version;

    #[test]
    fn a_version_is_major_minor_patch_only() {
        for text in ["0.2", "0.2.1-nightly.1", "0.2.1.0"] {
            text.parse::<Version>().expect_err(text);
        }
    }
}
