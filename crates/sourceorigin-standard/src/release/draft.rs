//! A version's draft release on GitHub, which holds its notes for review until
//! it is published.

use std::fmt;

use super::channel::{Channel, GitHubRelease};
use super::notes::{Gaps, Notes};
use super::{Release, ReleaseError, Version};
use crate::workspace::CommandExt as _;

/// The line above a draft's notes that names the commit they go through.
pub(super) struct Through<'a>(pub(super) &'a str);

impl<'a> Through<'a> {
    const START: &'static str = "<!-- through ";
    const END: &'static str = " -->";

    /// The full hash of the commit the first line of `body` names, and the notes
    /// under it.
    fn split(body: &'a str) -> Option<(&'a str, &'a str)> {
        body.trim_start()
            .strip_prefix(Self::START)?
            .split_once(Self::END)
            .filter(|(commit, _)| {
                commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    }
}

impl fmt::Display for Through<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}{}", Self::START, self.0, Self::END)
    }
}

impl Release<'_> {
    /// The URL of `version`'s draft release on GitHub, where a person reviews and
    /// edits its notes. Without one, creates it with `gh`, titled `title`, with
    /// what `notes` returns, such as [`Release::request_notes`]'s, under a line
    /// naming `HEAD`, the commit they go through. One that exists keeps its
    /// notes: delete it on GitHub to start over. A dry run prints
    /// the command instead, and returns a placeholder.
    ///
    /// # Errors
    ///
    /// [`ReleaseError::Released`] when it is published, [`ReleaseError::Drafts`]
    /// when there are several, and when the workspace's version can't be read,
    /// the notes can't be written, or `notes`, git or `gh` fails.
    pub fn draft(
        self,
        version: Version,
        title: &str,
        notes: impl FnOnce() -> Result<String, ReleaseError>,
    ) -> Result<String, ReleaseError> {
        let tag = version.tag();
        let releases = self.github_releases()?;
        if GitHubRelease::published(&releases, &tag) {
            return Err(ReleaseError::Released(version));
        }
        match GitHubRelease::drafts(&releases, &tag)[..] {
            [] => {}
            [draft] => {
                println!("{tag} has a draft release already, which keeps its notes");
                return Ok(self.release_field(draft, ".html_url")?);
            }
            ref drafts => {
                return Err(ReleaseError::Drafts {
                    tag,
                    count: drafts.len(),
                });
            }
        }
        let commit = self.build(Channel::Stable)?.commit;
        let notes = format!("{}\n{}", Through(&commit), notes()?);
        let file = self.write_notes(&tag, &notes)?;
        let mut create = self.workspace.command("gh");
        create
            .args(["release", "create", &tag, "--draft", "--title", title])
            .arg("--notes-file")
            .arg(file);
        if self.dry_run {
            self.step(&mut create)?;
            return Ok(format!("<the draft release of {tag}>"));
        }
        let url = create.read()?;
        println!("created the draft release {url}");
        Ok(url)
    }

    /// Checks that `version` has a draft release on GitHub whose notes are ready
    /// to publish at `HEAD`: call it before anything that can't be undone, such
    /// as publishing crates. [`Release::publish_stable`] checks again.
    ///
    /// # Errors
    ///
    /// [`ReleaseError::Drafts`] unless there is one draft,
    /// [`ReleaseError::Through`] without the commit its notes go through,
    /// [`ReleaseError::NotMerged`] when `HEAD` doesn't contain that commit,
    /// [`ReleaseError::Unreviewed`] when they still have a warning,
    /// [`ReleaseError::Breaking`] when a breaking change landed after that
    /// commit, and when git or `gh` fails.
    pub fn check_notes(self, version: Version) -> Result<(), ReleaseError> {
        self.reviewed_notes(&self.github_releases()?, &version.tag())?;
        Ok(())
    }

    /// `tag`'s draft in `releases` and its notes, without the line naming their
    /// commit. Errors as [`Release::check_notes`] does.
    pub(super) fn reviewed_notes<'a>(
        self,
        releases: &'a [GitHubRelease],
        tag: &str,
    ) -> Result<(&'a GitHubRelease, String), ReleaseError> {
        let drafts = GitHubRelease::drafts(releases, tag);
        let [draft] = drafts[..] else {
            return Err(ReleaseError::Drafts {
                tag: tag.to_owned(),
                count: drafts.len(),
            });
        };
        let body = self.release_field(draft, ".body")?.replace("\r\n", "\n");
        let (commit, notes) =
            Through::split(&body).ok_or_else(|| ReleaseError::Through(tag.to_owned()))?;
        if notes.contains(Gaps::MARKER) {
            return Err(ReleaseError::Unreviewed(tag.to_owned()));
        }
        let changes = Notes::breaking_since(self.workspace, commit).map_err(|source| {
            ReleaseError::NotMerged {
                tag: tag.to_owned(),
                commit: commit.to_owned(),
                source,
            }
        })?;
        if !changes.is_empty() {
            return Err(ReleaseError::Breaking {
                tag: tag.to_owned(),
                commit: self.build(Channel::Stable)?.commit,
                changes: changes.join("\n"),
            });
        }
        Ok((draft, notes.to_owned()))
    }
}
