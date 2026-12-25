//! The steps the repositories' `cargo xtask release` and `publish` share:
//! choosing and setting the version, drafting the notes, the clean-tree
//! guard, the annotated tag, the milestone, and packing and publishing
//! builds on the stable and nightly channels. Each repository orders them,
//! and adds its own, in its xtask.

mod channel;
mod draft;
mod manifest;
mod notes;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

pub use self::channel::{Build, BuildVersion, Channel};
use self::manifest::Manifest;
pub use self::notes::{FirstRelease, Notes, NotesError, Style};
use crate::workspace::{CommandExt as _, Workspace, line};
use crate::{CommandError, MetadataError, ReadError};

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
        let number = |part: &str| {
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            let leading_zero = part.len() > 1 && part.starts_with('0');
            part.parse::<u64>().ok().filter(|_| digits && !leading_zero)
        };
        let mut parts = text.split('.').map(number);
        let (Some(Some(major)), Some(Some(minor)), Some(Some(patch)), None) =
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

    /// The next minor version, such as `0.3.0` after `0.2.1`.
    #[must_use]
    pub const fn next_minor(self) -> Self {
        Self {
            minor: self.minor + 1,
            patch: 0,
            ..self
        }
    }
}

/// Why a step of a release failed.
#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    /// A command failed.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// The notes couldn't be drafted.
    #[error(transparent)]
    Notes(#[from] NotesError),
    /// The working tree has uncommitted changes, which `git status` lists.
    #[error("the working tree has uncommitted changes:\n{0}")]
    Dirty(String),
    /// The workspace's version isn't `major.minor.patch`.
    #[error("read the version in the root Cargo.toml's `[workspace.package]`")]
    Version(#[from] VersionError),
    /// `cargo metadata` couldn't list the workspace's crates.
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    /// A manifest couldn't be read.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// A manifest isn't TOML.
    #[error("parse {}", path.display())]
    Toml {
        /// The manifest.
        path: PathBuf,
        /// Where and why it doesn't parse.
        #[source]
        source: Box<toml_edit::TomlError>,
    },
    /// The root manifest, a release's description or its notes couldn't be
    /// written.
    #[error("write {}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// Why it couldn't be written.
        #[source]
        source: std::io::Error,
    },
    /// The root manifest has no `version` in `[workspace.package]`.
    #[error("the root Cargo.toml sets no `version` in `[workspace.package]`")]
    NoVersion,
    /// A path dependency on a crate with the workspace's version requires
    /// something other than one version, such as `>=0.1, <0.3`.
    #[error(
        "the root Cargo.toml requires `{name}` at `{requirement}`: require one version, such as `0.2.0` or `=0.2.0`"
    )]
    Requirement {
        /// The dependency's key in `[workspace.dependencies]`.
        name: String,
        /// Its `version`.
        requirement: String,
    },
    /// The requested version is lower than the workspace's.
    #[error("the workspace is at {current} already, past {requested}")]
    Behind {
        /// The version requested.
        requested: Version,
        /// The workspace's version.
        current: Version,
    },
    /// GitHub has no draft release of the version to publish, or several.
    #[error("GitHub has {count} draft releases of {tag}: it takes one, with the reviewed notes")]
    Drafts {
        /// The version's tag.
        tag: String,
        /// How many there are.
        count: usize,
    },
    /// The draft release's notes still have the warning of what to check.
    #[error(
        "the notes of {0}'s draft release still have a warning, with `{marker}`: do what it says, then delete it",
        marker = notes::Gaps::MARKER
    )]
    Unreviewed(String),
    /// The draft release's notes don't start with the commit they were reviewed
    /// through.
    #[error(
        "the notes of {0}'s draft release don't start with `{through}`: restore the line, with the commit they were reviewed through",
        through = draft::Through("<commit>")
    )]
    Through(String),
    /// The commit the notes were reviewed through isn't one `HEAD` contains.
    #[error(
        "the notes of {tag}'s draft release were reviewed through {commit}, which this checkout's history doesn't have: name a commit on main there, and check out the whole history"
    )]
    NotMerged {
        /// The version's tag.
        tag: String,
        /// The commit the notes name.
        commit: String,
        /// How git failed to compare it with `HEAD`.
        #[source]
        source: CommandError,
    },
    /// The draft release was deleted and made again while its files uploaded.
    #[error(
        "{0}'s draft release was replaced during the upload: review the new one, then publish again"
    )]
    Replaced(String),
    /// Breaking changes landed after the notes were reviewed.
    #[error(
        "breaking changes landed after the notes of {tag}'s draft release were reviewed: cover them, then put {commit} on its first line:\n{changes}"
    )]
    Breaking {
        /// The version's tag.
        tag: String,
        /// The commit to publish.
        commit: String,
        /// Their subjects, one per line.
        changes: String,
    },
    /// The version has its tag on `origin`, or its release on GitHub.
    #[error("{} is already released", .0.tag())]
    Released(Version),
    /// `origin` doesn't have the build's tag on its commit.
    #[error("origin has no tag {tag} on {commit}: publish from the tagged commit")]
    Untagged {
        /// The tag.
        tag: String,
        /// The build's commit.
        commit: String,
    },
}

/// The steps of a release or publish of a workspace, from its root. In a
/// dry run, each step that changes anything outside the checkout, or its
/// version, only prints what it would do.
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

    /// The workspace's version, `version` in the root manifest's
    /// `[workspace.package]`.
    ///
    /// # Errors
    ///
    /// When the manifest can't be read or parsed, or its version is missing
    /// or isn't `major.minor.patch`.
    pub fn version(self) -> Result<Version, ReleaseError> {
        Ok(Manifest::load(self.workspace)?.version)
    }

    /// The version to release: `requested`, or without one the workspace's
    /// until it has a tag on `origin`, then the next minor version.
    ///
    /// # Errors
    ///
    /// [`ReleaseError::Behind`] when `requested` is lower than the
    /// workspace's version, [`ReleaseError::Released`] when the version to
    /// release has a tag on `origin`, and when the workspace's version or
    /// `origin`'s tags can't be read.
    pub fn next_version(self, requested: Option<Version>) -> Result<Version, ReleaseError> {
        let current = self.version()?;
        let released = self.released()?;
        let version = match requested {
            Some(requested) if requested < current => {
                return Err(ReleaseError::Behind { requested, current });
            }
            Some(requested) => requested,
            None if released.contains(&current) => current.next_minor(),
            None => current,
        };
        if released.contains(&version) {
            return Err(ReleaseError::Released(version));
        }
        Ok(version)
    }

    /// The highest released version below `version`, whose tag it fetches
    /// from `origin`, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// When git fails.
    pub fn previous(self, version: Version) -> Result<Option<Version>, CommandError> {
        let previous = self.released()?.range(..version).next_back().copied();
        if let Some(previous) = previous {
            self.fetch_tag(&previous.tag())?;
        }
        Ok(previous)
    }

    /// The versions with a `v<version>` tag on `origin`. Other tags, a
    /// pre-release's included, don't count.
    fn released(self) -> Result<BTreeSet<Version>, CommandError> {
        Ok(self
            .tags()?
            .released()
            .map(|(version, _)| version)
            .collect())
    }

    /// Sets the workspace's version to `version` in the root manifest's
    /// `[workspace.package]` and in each versioned path dependency on a crate
    /// that inherits it, keeping operators such as `=`, then in `Cargo.lock`.
    /// Files that already have it don't change. A dry run only prints what
    /// it would do.
    ///
    /// # Errors
    ///
    /// When a manifest can't be read, parsed or written, or the root one has
    /// no valid version, [`ReleaseError::Requirement`] when a dependency
    /// doesn't require one version, or when `cargo update` fails.
    pub fn set_version(self, version: Version) -> Result<(), ReleaseError> {
        let mut manifest = Manifest::load(self.workspace)?;
        let current = manifest.version;
        manifest.set_version(version)?;
        if current != version {
            let verb = if self.dry_run { "would set" } else { "setting" };
            println!("{verb} the workspace's version from {current} to {version}");
        }
        if !self.dry_run {
            manifest.save()?;
        }
        Ok(self.step(
            self.workspace
                .command("cargo")
                .args(["update", "--workspace"]),
        )?)
    }

    /// Packs `files`, each a file or directory and its path in the archive, in
    /// `dist/<name>.tar.gz` of Cargo's target directory, under one directory
    /// named `name`, and returns its path. List a directory before any file that
    /// goes inside it. It replaces an archive of that name. Everything in it
    /// belongs to root, whoever packs it, and it needs `cp` and `tar`, GNU's on
    /// Linux and the system's on macOS.
    ///
    /// # Errors
    ///
    /// When a file is missing, or the archive can't be written.
    pub fn archive(self, name: &str, files: &[(PathBuf, &str)]) -> Result<PathBuf, ReleaseError> {
        let target = self.workspace.target_dir()?;
        let dist = target.join("dist");
        let staging = target.join(format!("archive/{}.staging", name.replace('/', "-")));
        let root = staging.join(name);
        let run = |program: &str, args: &[&Path]| self.workspace.command(program).args(args).run();
        run("rm", &[Path::new("-rf"), &staging])?;
        for (from, to) in files {
            let to = root.join(to);
            run("mkdir", &[Path::new("-p"), to.parent().unwrap_or(&root)])?;
            run("cp", &[Path::new("-RL"), from, &to])?;
        }
        let owner: &[&str] = if cfg!(target_os = "macos") {
            &["--uid", "0", "--gid", "0", "--no-xattrs"]
        } else {
            &["--owner=0", "--group=0", "--numeric-owner"]
        };
        run("mkdir", &[Path::new("-p"), &dist])?;
        let archive = dist.join(format!("{name}.tar.gz"));
        self.workspace
            .command("tar")
            .env("COPYFILE_DISABLE", "1")
            .args(["-c", "-z"])
            .args(owner)
            .arg("-f")
            .arg(&archive)
            .arg("-C")
            .args([&staging, Path::new(name)])
            .run()?;
        run("rm", &[Path::new("-rf"), &staging])?;
        println!("wrote {}", archive.display());
        Ok(archive)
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
    /// When `gh` fails.
    pub fn close_milestone(self, version: Version) -> Result<(), CommandError> {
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
        self.step(self.workspace.command("gh").args([
            "api",
            "--method",
            "PATCH",
            "--silent",
            &format!("repos/{{owner}}/{{repo}}/milestones/{number}"),
            "--field",
            "state=closed",
        ]))
    }
}
