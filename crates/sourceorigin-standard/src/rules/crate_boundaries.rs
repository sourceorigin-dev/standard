//! `crate-boundaries`: each crate `standard.toml` bounds depends on none of
//! the crates its boundary forbids.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{Finding, Repository};
use crate::config::{self, CrateBoundary};
use crate::metadata::{DependencyKind, Package};

impl Repository {
    /// Each forbidden crate a bounded crate reaches, through its normal and
    /// build dependencies (and its dev-dependencies, when its boundary says
    /// so) and the normal and build dependencies of the workspace crates
    /// they lead to, and each boundary naming no workspace crate.
    pub(super) fn crate_boundaries(&self) -> Vec<Finding> {
        let packages: BTreeMap<&str, &Package> = self
            .workspace
            .metadata
            .packages
            .iter()
            .map(|package| (package.name.as_str(), package))
            .collect();
        self.config
            .crate_boundaries
            .iter()
            .flat_map(
                |boundary| match packages.get(boundary.krate.value.as_str()) {
                    Some(package) => self.crossings(boundary, package, &packages),
                    None => vec![Finding {
                        path: config::PATH.into(),
                        line: boundary.krate.line,
                        message: format!(
                            "`crate-boundaries` bounds `{}`, no workspace crate: remove its entry",
                            boundary.krate.value
                        ),
                    }],
                },
            )
            .collect()
    }

    /// The forbidden crates `package` reaches, each by its shortest path,
    /// found at the line of the dependency that path starts with.
    fn crossings(
        &self,
        boundary: &CrateBoundary,
        package: &Package,
        packages: &BTreeMap<&str, &Package>,
    ) -> Vec<Finding> {
        let path = self
            .workspace
            .metadata
            .relative(&package.manifest_path)
            .to_owned();
        let manifest = self
            .workspace
            .manifests
            .iter()
            .find(|manifest| manifest.path == path);
        let mut reached = BTreeSet::new();
        let mut queue = VecDeque::from([(package, Vec::new())]);
        let mut findings = Vec::new();
        while let Some((from, via)) = queue.pop_front() {
            let counts_dev = boundary.dev_dependencies && via.is_empty();
            for dependency in from
                .dependencies
                .iter()
                .filter(|dependency| counts_dev || dependency.kind != Some(DependencyKind::Dev))
            {
                let name = dependency.name.as_str();
                if name == package.name || !reached.insert(name) {
                    continue;
                }
                let mut through = via.clone();
                through.push(name);
                if boundary.forbidden.iter().any(|forbidden| forbidden == name) {
                    findings.push(Finding {
                        path: path.clone(),
                        line: manifest
                            .and_then(|manifest| {
                                Some(manifest.line(manifest.value.declaration(through[0])?))
                            })
                            .unwrap_or(1),
                        message: format!(
                            "`{}` depends on `{name}`{}, but it {}: remove the dependency, or \
                             move the code that needs it to a crate its boundary allows",
                            package.name,
                            match via.as_slice() {
                                [] => String::new(),
                                via => format!(" through `{}`", via.join("` → `")),
                            },
                            boundary.reason
                        ),
                    });
                }
                if let Some(next) = packages.get(name) {
                    queue.push_back((next, through));
                }
            }
        }
        findings
    }
}
