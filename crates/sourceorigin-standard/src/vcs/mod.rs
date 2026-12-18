//! The files the rules read and the comparison that selects CI jobs.

mod git;
mod origin;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobSet};

use crate::{Workspace, check_changed, rules};

/// The working copy that supplies paths and file state.
#[derive(Clone, Copy)]
pub(crate) enum Vcs<'a> {
    Git(Workspace<'a>),
    Origin(Workspace<'a>),
}

impl<'a> Workspace<'a> {
    /// Lists files matching the root-relative glob `pattern`, or all for `**`.
    pub(crate) fn inventory(self, pattern: &str) -> Result<Files<'a>, rules::Error> {
        let vcs = self.vcs();
        let paths = match vcs {
            Vcs::Git(workspace) => workspace.git_files(pattern)?,
            Vcs::Origin(workspace) => workspace.origin_files(pattern)?,
        };
        Ok(Files {
            root: self.root(),
            paths,
            vcs,
        })
    }

    /// Uses `paths` as the inventory and the working copy for attributes and fixes.
    pub(crate) fn with_paths(self, paths: BTreeSet<String>) -> Files<'a> {
        Files {
            root: self.root(),
            paths,
            vcs: self.vcs(),
        }
    }

    /// Git wins in a colocated checkout, including a linked worktree.
    pub(crate) fn vcs(self) -> Vcs<'a> {
        if self.root().join(".origin").is_dir() && !self.root().join(".git").exists() {
            Vcs::Origin(self)
        } else {
            Vcs::Git(self)
        }
    }
}

impl Vcs<'_> {
    /// Returns Git's merge base description and the paths changed since,
    /// including both names of a rename. Fails in Origin or if Git can't
    /// find the merge base or list the paths.
    pub(crate) fn changed_paths(
        self,
        base: &str,
    ) -> Result<(String, BTreeSet<String>), check_changed::Error> {
        match self {
            Self::Git(workspace) => workspace.git_changes(base),
            Self::Origin(_) => Err(check_changed::Error::OriginBase {
                base: base.to_owned(),
            }),
        }
    }
}

/// One inventory, shared by every rule in a run.
pub(crate) struct Files<'a> {
    pub(crate) root: &'a Path,
    pub(crate) paths: BTreeSet<String>,
    vcs: Vcs<'a>,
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

    /// Paths under `dir` known to be recoverable after a deletion.
    pub(crate) fn tracked(&self, dir: &str) -> Result<Tracked, rules::Error> {
        match self.vcs {
            Vcs::Git(workspace) => Ok(Tracked::Index(
                workspace
                    .git_listed("--cached", dir)?
                    .into_iter()
                    .map(PathBuf::from)
                    .collect(),
            )),
            Vcs::Origin(_) => Ok(Tracked::Unknown),
        }
    }

    /// Tracked paths under `dir` whose current contents differ from the index.
    pub(crate) fn modified(&self, dir: &str) -> Result<BTreeSet<String>, rules::Error> {
        match self.vcs {
            Vcs::Git(workspace) => Ok(workspace.git_listed("--modified", dir)?),
            Vcs::Origin(_) => Ok(BTreeSet::new()),
        }
    }

    /// How the working copy marks each path, including missing skill copies.
    pub(crate) fn linguist_generated<'a>(
        &self,
        paths: &'a BTreeSet<String>,
    ) -> Result<BTreeMap<&'a str, Generated>, rules::Error> {
        match self.vcs {
            Vcs::Git(workspace) => Ok(workspace.git_generated(paths)?),
            Vcs::Origin(workspace) => workspace.origin_generated(paths),
        }
    }
}

/// What the working copy can restore after a fix removes a skill file.
#[derive(Debug, Default)]
pub(crate) enum Tracked {
    Index(BTreeSet<PathBuf>),
    #[default]
    Unknown,
}

impl Tracked {
    /// Why a fix must leave `path` alone, unless it has a recorded copy.
    pub(crate) fn protected(&self, path: &Path) -> Option<&'static str> {
        match self {
            Self::Unknown => Some("Origin can't confirm a recoverable copy"),
            Self::Index(paths) if !paths.contains(path) => Some("git doesn't track it"),
            Self::Index(_) => None,
        }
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
