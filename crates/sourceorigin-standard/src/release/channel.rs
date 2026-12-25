//! The stable and nightly channels, and publishing a build on one.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use super::notes::Gaps;
use super::{Notes, Release, ReleaseError, Version};
use crate::CommandError;
use crate::workspace::CommandExt as _;

/// The longest description of a release GitHub takes, in characters.
const BODY_LIMIT: usize = 125_000;

/// How many days after it is published a nightly is deleted, once a newer one
/// is published.
const NIGHTLY_DAYS: u32 = 14;

/// A stream of builds users can follow, whose tag on `origin`, `stable` or
/// `nightly`, is its newest build's commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// The versions a person releases.
    Stable,
    /// Builds of the latest `main`, as GitHub prereleases.
    Nightly,
}

impl fmt::Display for Channel {
    /// Its tag.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        })
    }
}

/// A build's version, such as `0.2.0` or `0.3.0-nightly.20261125T143012`.
/// Within a channel, a newer build's is greater.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BuildVersion {
    /// A stable build's: the released version.
    Stable(Version),
    /// A nightly's.
    Nightly {
        /// The next minor version after the workspace's.
        next: Version,
        /// Its commit's time in UTC, such as `20261125T143012`.
        time: String,
    },
}

impl BuildVersion {
    /// The channel it is a version of.
    #[must_use]
    pub const fn channel(&self) -> Channel {
        match self {
            Self::Stable(_) => Channel::Stable,
            Self::Nightly { .. } => Channel::Nightly,
        }
    }

    /// Whether `other` is a newer version of the same channel.
    fn precedes(&self, other: &Self) -> bool {
        self.channel() == other.channel() && self < other
    }

    /// `v<version>`, its tag and its GitHub release's.
    #[must_use]
    pub fn tag(&self) -> String {
        format!("v{self}")
    }

    /// The version `tag` is of, or `None` when it isn't a build's.
    fn from_tag(tag: &str) -> Option<Self> {
        let version = tag.strip_prefix('v')?;
        let Some((next, time)) = version.split_once("-nightly.") else {
            return version.parse().ok().map(Self::Stable);
        };
        let next = next.parse().ok()?;
        let (date, clock) = time.split_once('T')?;
        let digits = |text: &str, count| {
            text.len() == count && text.bytes().all(|byte| byte.is_ascii_digit())
        };
        (digits(date, 8) && digits(clock, 6)).then(|| Self::Nightly {
            next,
            time: time.to_owned(),
        })
    }
}

impl fmt::Display for BuildVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stable(version) => version.fmt(f),
            Self::Nightly { next, time } => write!(f, "{next}-nightly.{time}"),
        }
    }
}

/// A build of `HEAD` for a channel, from [`Release::build`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    /// Its version, which names its channel.
    pub version: BuildVersion,
    /// The full hash of its commit.
    pub commit: String,
    /// When that commit was made, in Unix seconds.
    pub committed_at: String,
}

/// The tags on `origin`, each with the commit it names.
pub(super) struct Tags(BTreeMap<String, String>);

impl Tags {
    /// The versions of the builds with a tag, each with its commit.
    fn builds(&self) -> impl Iterator<Item = (BuildVersion, &str)> {
        self.0
            .iter()
            .filter_map(|(tag, commit)| Some((BuildVersion::from_tag(tag)?, commit.as_str())))
    }

    /// The released versions, each with its commit.
    pub(super) fn released(&self) -> impl Iterator<Item = (Version, &str)> {
        self.builds().filter_map(|(build, commit)| match build {
            BuildVersion::Stable(version) => Some((version, commit)),
            BuildVersion::Nightly { .. } => None,
        })
    }

    /// Whether `tag` names `commit`.
    fn names(&self, tag: &str, commit: &str) -> bool {
        self.0.get(tag).is_some_and(|named| named == commit)
    }

    /// The tag of the build before `build` on its channel. A first nightly
    /// follows the newest release of another commit.
    fn previous(&self, build: &Build) -> Option<String> {
        let previous = self
            .builds()
            .map(|(version, _)| version)
            .filter(|version| version.precedes(&build.version))
            .max();
        let released = || match &build.version {
            BuildVersion::Stable(_) => None,
            BuildVersion::Nightly { next, .. } => self
                .released()
                .filter(|(version, commit)| version < next && *commit != build.commit)
                .map(|(version, _)| BuildVersion::Stable(version))
                .max(),
        };
        previous.or_else(released).map(|version| version.tag())
    }
}

/// A release on GitHub.
struct GitHubRelease {
    tag: String,
    id: String,
    state: State,
}

/// Whether a [`GitHubRelease`] is a draft, published, or a prerelease
/// published over [`NIGHTLY_DAYS`] ago.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Not published.
    Draft,
    /// Published, and not an old prerelease.
    Published,
    /// A prerelease published over [`NIGHTLY_DAYS`] ago.
    OldPrerelease,
}

impl Release<'_> {
    /// The build of `HEAD` for `channel`. A stable one has the workspace's
    /// version. A nightly's is the next minor version with its commit's time,
    /// which sorts after every patch of the workspace's version and before
    /// the next minor release.
    ///
    /// # Errors
    ///
    /// When the workspace's version can't be read or git fails.
    pub fn build(self, channel: Channel) -> Result<Build, ReleaseError> {
        let version = self.version()?;
        let head = |format: &str| {
            self.workspace
                .command("git")
                .env("TZ", "UTC0")
                .args(["log", "-1", "--date=format-local:%Y%m%dT%H%M%S", format])
                .read()
        };
        Ok(Build {
            version: match channel {
                Channel::Stable => BuildVersion::Stable(version),
                Channel::Nightly => BuildVersion::Nightly {
                    next: version.next_minor(),
                    time: head("--format=%cd")?,
                },
            },
            commit: head("--format=%H")?,
            committed_at: head("--format=%ct")?,
        })
    }

    /// The tag of the build before `build` on its channel, which it fetches
    /// from `origin`: what its notes start from. A first nightly's is the
    /// newest release on another commit, and a first release has none.
    ///
    /// # Errors
    ///
    /// When git fails.
    pub fn previous_build(self, build: &Build) -> Result<Option<String>, CommandError> {
        let previous = self.tags()?.previous(build);
        if let Some(tag) = &previous {
            self.fetch_tag(tag)?;
        }
        Ok(previous)
    }

    /// Whether `build`'s channel is at its commit, or has a newer nightly
    /// when it is one, so there is nothing to build or publish.
    ///
    /// # Errors
    ///
    /// When git fails.
    pub fn is_published(self, build: &Build) -> Result<bool, CommandError> {
        let tags = self.tags()?;
        let channel = build.version.channel();
        Ok(tags.names(&channel.to_string(), &build.commit)
            || channel == Channel::Nightly
                && tags
                    .builds()
                    .any(|(other, _)| build.version.precedes(&other)))
    }

    /// Publishes `build` on its channel with `gh`, as steps: creates its GitHub
    /// release, titled `title`, with `files` and `notes`, then points the
    /// channel's tag at its commit. A nightly also deletes the older
    /// ones published over 14 days ago or left as drafts. Once the channel has a
    /// newer version, a nightly changes nothing, and a stable build only gets
    /// its release. After a failure, run it again: it replaces a draft.
    ///
    /// # Errors
    ///
    /// [`ReleaseError::Untagged`] when `origin` doesn't have a stable build's tag
    /// on its commit, [`ReleaseError::Unreviewed`] when `notes` still have
    /// [`Release::save_notes`]'s warning, and when a file, git or `gh` fails.
    pub fn publish(
        self,
        build: &Build,
        title: &str,
        notes: &str,
        files: &[PathBuf],
    ) -> Result<(), ReleaseError> {
        if notes.contains(Gaps::ALERT) {
            return Err(ReleaseError::Unreviewed);
        }
        let tags = self.tags()?;
        let tag = build.version.tag();
        let nightly = build.version.channel() == Channel::Nightly;
        let untagged = match tags.0.get(&tag) {
            Some(commit) => *commit != build.commit,
            None => !nightly,
        };
        if untagged {
            return Err(ReleaseError::Untagged {
                tag,
                commit: build.commit.clone(),
            });
        }
        let releases = self.github_releases()?;
        let superseded = releases.iter().any(|release| {
            release.state != State::Draft
                && BuildVersion::from_tag(&release.tag)
                    .is_some_and(|other| build.version.precedes(&other))
        });
        if nightly && superseded {
            println!("the nightly channel has a newer build than {tag}");
            return Ok(());
        }
        let mut published = false;
        for release in releases.iter().filter(|release| release.tag == tag) {
            if release.state == State::Draft {
                self.delete(&format!("releases/{}", release.id))?;
            } else {
                println!("{tag} is already published");
                published = true;
            }
        }
        if !published {
            let body = self.body(build, notes, tags.previous(build).as_deref())?;
            let mut create = self.workspace.command("gh");
            create.args(["release", "create", &tag, "--title", title]);
            if nightly {
                create.args(["--target", &build.commit, "--prerelease", "--latest=false"]);
            } else {
                create.arg("--verify-tag");
                if superseded {
                    create.arg("--latest=false");
                }
            }
            self.step(create.arg("--notes-file").arg(body).args(files))?;
        }
        if !superseded {
            self.move_channel(build, &tags)?;
        }
        if nightly {
            self.delete_old_nightlies(&build.version, &releases);
        }
        Ok(())
    }

    /// Writes the description of `build`'s release to a file in Cargo's
    /// target directory and returns its path: `notes`, then GitHub's list of
    /// pull requests since `previous`, collapsed. Without notes it is that
    /// list, and one too long for GitHub becomes its link to the comparison.
    fn body(
        self,
        build: &Build,
        notes: &str,
        previous: Option<&str>,
    ) -> Result<PathBuf, ReleaseError> {
        let tag = build.version.tag();
        let mut generate = self.workspace.command("gh");
        generate
            .args(["api", "repos/{owner}/{repo}/releases/generate-notes"])
            .args(["--raw-field", &format!("tag_name={tag}")])
            .args(["--raw-field", &format!("target_commitish={}", build.commit)])
            .args(["--jq", ".body"]);
        if let Some(previous) = previous {
            generate.args(["--raw-field", &format!("previous_tag_name={previous}")]);
        }
        let changelog = generate.read()?;
        let notes = notes.trim();
        let mut body = if notes.is_empty() {
            changelog.clone()
        } else {
            format!(
                "{notes}\n\n<details>\n<summary>Full changelog</summary>\n\n{changelog}\n\n</details>\n"
            )
        };
        if body.chars().count() > BODY_LIMIT {
            let link = changelog.lines().next_back().unwrap_or_default();
            body = format!("{notes}\n\n{link}\n");
        }
        let directory = self.workspace.target_dir()?;
        let path = directory.join(format!("release-notes-{tag}.md"));
        let write = |path: &Path| {
            std::fs::create_dir_all(&directory)?;
            std::fs::write(path, body)
        };
        write(&path).map_err(|source| ReleaseError::Write {
            path: path.clone(),
            source,
        })?;
        Ok(path)
    }

    /// Points the tag of `build`'s channel at its commit, by deleting it and
    /// creating it again: a workflow's token can't move one across commits
    /// that change workflows.
    fn move_channel(self, build: &Build, tags: &Tags) -> Result<(), CommandError> {
        let channel = build.version.channel().to_string();
        if tags.names(&channel, &build.commit) {
            return Ok(());
        }
        if tags.0.contains_key(&channel) {
            self.delete(&format!("git/refs/tags/{channel}"))?;
        }
        self.step(
            self.workspace
                .command("gh")
                .args(["api", "--silent", "repos/{owner}/{repo}/git/refs"])
                .args(["--raw-field", &format!("ref=refs/tags/{channel}")])
                .args(["--raw-field", &format!("sha={}", build.commit)]),
        )
    }

    /// Deletes the nightlies of `releases` before `newest` that are old or
    /// drafts, then their tags. A failure prints a warning: the next nightly
    /// deletes a release that stays, but not a tag that lost its release.
    fn delete_old_nightlies(self, newest: &BuildVersion, releases: &[GitHubRelease]) {
        for release in releases {
            let superseded =
                BuildVersion::from_tag(&release.tag).is_some_and(|build| build.precedes(newest));
            if !superseded || release.state == State::Published {
                continue;
            }
            let deleted = self
                .delete(&format!("releases/{}", release.id))
                .and_then(|()| match release.state {
                    State::Draft => Ok(()),
                    _ => self.delete(&format!("git/refs/tags/{}", release.tag)),
                });
            if let Err(error) = deleted {
                Notes::warn("couldn't delete an old nightly", Some(&error));
            }
        }
    }

    /// Deletes what is at `path` in the repository's API on GitHub, as a step.
    fn delete(self, path: &str) -> Result<(), CommandError> {
        self.step(
            self.workspace
                .command("gh")
                .args(["api", "--method", "DELETE"])
                .arg(format!("repos/{{owner}}/{{repo}}/{path}")),
        )
    }

    /// The repository's releases on GitHub, drafts included when the token can
    /// write them.
    fn github_releases(self) -> Result<Vec<GitHubRelease>, CommandError> {
        let query = format!(
            r#"(now - {NIGHTLY_DAYS} * 86400 | floor | todate) as $old
            | .[] | [.tag_name, .id, if .draft then "draft" elif .prerelease and .published_at < $old then "old" else "published" end]
            | @tsv"#
        );
        Ok(self
            .workspace
            .command("gh")
            .args([
                "api",
                "--paginate",
                "repos/{owner}/{repo}/releases?per_page=100",
            ])
            .args(["--jq", &query])
            .read()?
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t').map(str::to_owned);
                Some(GitHubRelease {
                    tag: fields.next()?,
                    id: fields.next()?,
                    state: match fields.next()?.as_str() {
                        "draft" => State::Draft,
                        "old" => State::OldPrerelease,
                        _ => State::Published,
                    },
                })
            })
            .collect())
    }

    /// The tags on `origin`, each with the commit it names.
    pub(super) fn tags(self) -> Result<Tags, CommandError> {
        let mut tags = BTreeMap::new();
        for line in self
            .workspace
            .command("git")
            .args(["ls-remote", "--tags", "origin"])
            .read()?
            .lines()
        {
            if let Some((hash, name)) = line.split_once("\trefs/tags/") {
                let name = name.strip_suffix("^{}").unwrap_or(name);
                tags.insert(name.to_owned(), hash.to_owned());
            }
        }
        Ok(Tags(tags))
    }

    /// Fetches `tag` from `origin`.
    pub(super) fn fetch_tag(self, tag: &str) -> Result<(), CommandError> {
        self.workspace
            .command("git")
            .args(["fetch", "--quiet", "origin", "tag", tag])
            .run()
    }
}
