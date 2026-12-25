//! Notes drafted in GitHub Actions, where the `OpenAI` key is a secret.

use std::path::PathBuf;

use super::Notes;
use super::gaps::Gaps;
use super::model::Model;
use crate::File;
use crate::release::{Channel, Release, ReleaseError, Version};
use crate::workspace::CommandExt as _;

impl Release<'_> {
    /// The notes of the commits after `previous` through `HEAD`, drafted by a
    /// run of the repository's `release-notes.yml` on `main`, which this starts,
    /// prints the URL of and waits for. `HEAD` must be on `origin`'s `main`.
    /// The crate's docs show the workflow, which calls [`Release::save_notes`].
    /// Notes the model didn't write in full start with a warning that says
    /// why, also printed. A dry run only prints the request, and returns `None`.
    ///
    /// # Errors
    ///
    /// When the run can't start or fails, or when it has no notes of `HEAD`.
    pub fn request_notes(self, previous: Option<Version>) -> Result<Option<String>, ReleaseError> {
        let commit = self.build(Channel::Stable)?.commit;
        let previous = previous.map_or_default(Version::tag);
        let mut dispatch = self.workspace.command("gh");
        dispatch
            .args(["api", "--method", "POST"])
            .arg("repos/{owner}/{repo}/actions/workflows/release-notes.yml/dispatches")
            .args(["--header", "X-GitHub-Api-Version: 2026-03-10"])
            .args(["--raw-field", "ref=main"])
            .args(["--raw-field", &format!("inputs[commit]={commit}")])
            .args(["--raw-field", &format!("inputs[previous]={previous}")])
            .args(["--jq", r#""\(.workflow_run_id) \(.html_url)""#]);
        if self.dry_run {
            self.step(&mut dispatch)?;
            return Ok(None);
        }
        let started = dispatch.read()?;
        let (run, url) = started.split_once(' ').unwrap_or((&started, ""));
        println!("drafting the release notes of {commit} in {url}");
        self.workspace
            .command("gh")
            .args(["run", "watch", run, "--exit-status", "--compact"])
            .args(["--interval", "10"])
            .run()?;
        let directory = self.notes_directory()?.join(run);
        self.workspace
            .command("gh")
            .args(["run", "download", run, "--name", "release-notes", "--dir"])
            .arg(&directory)
            .run()?;
        let notes = File(&directory.join(format!("{commit}.md"))).required_text()?;
        if notes.starts_with(Gaps::ALERT) {
            Notes::warn(
                "the model didn't write all of the notes: they start with why",
                None,
            );
        }
        Ok(Some(notes))
    }

    /// Drafts `notes` of the commits after `previous`, a tag, through `HEAD`,
    /// as [`Notes::draft`] does, and writes them to
    /// `release-notes/<commit>.md` in Cargo's target directory, for the
    /// workflow of [`Release::request_notes`] to upload. Returns the path.
    /// What the model didn't write is in a warning at the top.
    ///
    /// # Errors
    ///
    /// When the workspace's version or target directory can't be read, git can't
    /// list the commits, there are none to describe, or the file can't be
    /// written.
    pub fn save_notes(
        self,
        notes: &Notes<'_>,
        previous: Option<&str>,
        api_key: Option<&str>,
    ) -> Result<PathBuf, ReleaseError> {
        let commit = self.build(Channel::Stable)?.commit;
        let model = Model::new(self.workspace, api_key);
        let (text, gaps) = notes.draft_with(self.workspace, previous, model.as_ref())?;
        let directory = self.notes_directory()?;
        let path = directory.join(format!("{commit}.md"));
        std::fs::create_dir_all(&directory)
            .and_then(|()| std::fs::write(&path, gaps.mark(&text)))
            .map_err(|source| ReleaseError::Write {
                path: path.clone(),
                source,
            })?;
        println!("wrote {}", path.display());
        Ok(path)
    }

    /// Where notes drafted in GitHub Actions are, in Cargo's target directory.
    fn notes_directory(self) -> Result<PathBuf, ReleaseError> {
        Ok(self.workspace.target_dir()?.join("release-notes"))
    }
}
