//! The files the rules read and the comparison that selects CI jobs.

mod git;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use globset::{GlobBuilder, GlobSet};

use crate::{CommandError, Workspace, rules};

impl<'a> Workspace<'a> {
    /// Lists the files visible to the standard, relative to the workspace root.
    /// Use this to filter new files when supplying a comparison to
    /// [`Ci::run_with_paths`](crate::check_changed::Ci::run_with_paths).
    /// Keep modified and deleted paths even when they aren't listed.
    ///
    /// # Errors
    ///
    /// When the working copy can't be listed or a path isn't UTF-8.
    pub fn files(self) -> Result<BTreeSet<String>, rules::Error> {
        Ok(self.git_files()?)
    }

    /// The files shared by the rules in a single run.
    pub(crate) fn inventory(self) -> Result<Files<'a>, rules::Error> {
        Ok(Files {
            root: self.root(),
            paths: self.files()?,
        })
    }
}

/// One inventory, shared by every rule in a run.
pub(crate) struct Files<'a> {
    pub(crate) root: &'a Path,
    pub(crate) paths: BTreeSet<String>,
}

impl Files<'_> {
    /// Files matching any of the root-relative globs. Only `**` crosses directories.
    pub(crate) fn matching(
        &self,
        patterns: &[&str],
    ) -> Result<impl Iterator<Item = &String>, rules::Error> {
        let mut builder = GlobSet::builder();
        for pattern in patterns {
            builder.add(GlobBuilder::new(pattern).literal_separator(true).build()?);
        }
        let set = builder.build()?;
        Ok(self.paths.iter().filter(move |path| set.is_match(path)))
    }

    /// The tracked paths under `dir`, relative to the workspace root.
    pub(crate) fn tracked(&self, dir: &str) -> Result<BTreeSet<String>, CommandError> {
        Workspace::new(self.root).git_listed("--cached", dir)
    }

    /// Tracked paths under `dir` whose current contents differ from the index.
    pub(crate) fn modified(&self, dir: &str) -> Result<BTreeSet<String>, CommandError> {
        Workspace::new(self.root).git_listed("--modified", dir)
    }

    /// How the working copy marks each path, including missing skill copies.
    pub(crate) fn linguist_generated<'a>(
        &self,
        paths: &'a BTreeSet<String>,
    ) -> Result<BTreeMap<&'a str, Generated>, rules::Error> {
        Ok(Workspace::new(self.root).git_generated(paths)?)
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
