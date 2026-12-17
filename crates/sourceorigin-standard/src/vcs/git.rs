//! Git's index, working tree and merge base.

use std::collections::{BTreeMap, BTreeSet};

use super::Generated;
use crate::check_changed::Error;
use crate::{CommandError, CommandExt as _, Workspace};

impl Workspace<'_> {
    /// Tracked files still present in the working tree and untracked files
    /// Git doesn't ignore.
    pub(super) fn git_files(self, pattern: &str) -> Result<BTreeSet<String>, CommandError> {
        let selector = format!(":(glob){pattern}");
        let mut files = self.git_paths(&[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            &selector,
        ])?;
        for deleted in self.git_paths(&[
            "diff-files",
            "--name-only",
            "--diff-filter=D",
            "-z",
            "--",
            &selector,
        ])? {
            files.remove(&deleted);
        }
        Ok(files)
    }

    /// The files under `dir` listed by the index with `flag`.
    pub(super) fn git_listed(
        self,
        flag: &str,
        dir: &str,
    ) -> Result<BTreeSet<String>, CommandError> {
        self.git_paths(&["ls-files", flag, "-z", "--", &format!(":(glob){dir}/**")])
    }

    /// The paths `git` prints from the root with `args`, which hold `-z`
    /// to separate them with NUL, or a [`CommandError`] when git doesn't
    /// start, fails or prints something other than UTF-8.
    fn git_paths(self, args: &[&str]) -> Result<BTreeSet<String>, CommandError> {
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
    pub(super) fn git_generated(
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

    /// A description of the merge base of HEAD and `base`, and the paths
    /// relative to the repository root that differ from it. Includes both
    /// names of a rename and untracked files Git doesn't ignore. Fails if
    /// Git can't find the merge base or list the paths.
    pub(crate) fn changed_paths(self, base: &str) -> Result<(String, BTreeSet<String>), Error> {
        let merge_base = self
            .command("git")
            .args(["merge-base", base, "HEAD"])
            .read()
            .map_err(|source| Error::MergeBase {
                base: base.to_owned(),
                source,
            })?;
        let mut paths =
            self.git_paths(&["diff", "--name-only", "--no-renames", "-z", &merge_base])?;
        paths.extend(self.git_paths(&[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
        ])?);
        Ok((format!("{merge_base}, the merge base with {base}"), paths))
    }
}
