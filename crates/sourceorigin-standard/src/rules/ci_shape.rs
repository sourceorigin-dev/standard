//! `ci-shape`: CI sums its jobs up in one `ci` status, which the merge
//! queue waits on. The `changes` job and its filters are `check-changed`'s
//! drift check's.

use std::collections::BTreeSet;
use std::path::Path;

use super::fix::{Checked, Fix};
use super::workflows::Workflow;
use super::yaml::Node;
use super::{Finding, Repository};
use crate::config::{self, Listed};

/// The CI workflow, from the repository's root.
const PATH: &str = ".github/workflows/ci.yml";

/// The job summing the others up.
const CI: &str = "ci";

/// The conditions the `ci` job may run on: both run it when a job it needs
/// failed. `${{ !cancelled() }}` also skips it in a cancelled run, such as
/// one a newer run of the same pull request replaced.
const CI_IF: [&str; 2] = ["always()", "${{ !cancelled() }}"];

impl Workflow {
    /// The job `key`.
    fn job(&self, key: &str) -> Option<&Node> {
        self.jobs()
            .iter()
            .find(|(name, _)| name.as_str() == Some(key))
            .map(|(_, job)| job)
    }

    /// The jobs `job` needs, whether its `needs:` names one or lists several.
    fn needs(job: &Node) -> Vec<&str> {
        job.get("needs")
            .into_iter()
            .flat_map(|needs| {
                needs
                    .as_str()
                    .into_iter()
                    .chain(needs.items().iter().filter_map(Node::as_str))
            })
            .collect()
    }

    /// The `ci` job and each job that needs it, directly or through other
    /// jobs: they run after it, so it can't need them.
    fn after_ci(&self) -> BTreeSet<&str> {
        let mut after = BTreeSet::from([CI]);
        loop {
            let next: Vec<&str> = self
                .jobs()
                .iter()
                .filter_map(|(name, job)| {
                    let name = name.as_str()?;
                    let waits = Self::needs(job).iter().any(|need| after.contains(need));
                    (waits && !after.contains(name)).then_some(name)
                })
                .collect();
            if next.is_empty() {
                return after;
            }
            after.extend(next);
        }
    }

    /// Where the CI workflow breaks the standard's shape: each line with
    /// its message. `ci` needn't need the `watchers`.
    fn shape(&self, watchers: &[Listed]) -> Vec<(usize, String)> {
        let mut found = Vec::new();
        if !self.triggers().contains(&"merge_group") {
            found.push((
                self.document.get("on").map_or(1, |on| on.line),
                "CI doesn't run on `merge_group`: add the trigger, so the merge queue runs it"
                    .to_owned(),
            ));
        }
        let Some(ci) = self.job(CI) else {
            found.push((
                1,
                format!(
                    "no `{CI}` job: add one that needs every other job, runs `if: always()` or \
                     `if: ${{{{ !cancelled() }}}}`, and fails if any of them failed; with \
                     `standard / pr-checks`, it is one of the repository's two required checks"
                ),
            ));
            return found;
        };
        if !ci
            .get("if")
            .and_then(Node::as_str)
            .is_some_and(|condition| CI_IF.contains(&condition))
        {
            found.push((
                ci.line,
                format!(
                    "the `{CI}` job doesn't run `if: always()` or `if: ${{{{ !cancelled() }}}}`: \
                     add one, so a failure upstream fails it"
                ),
            ));
        }
        let needs = ci.get("needs");
        let needed = Self::needs(ci);
        let after = self.after_ci();
        let missing = self
            .jobs()
            .iter()
            .filter_map(|(name, _)| name.as_str())
            .filter(|&name| !after.contains(name) && !needed.contains(&name))
            .filter(|&name| !watchers.iter().any(|watcher| watcher.value == name));
        for name in missing {
            found.push((
                needs.map_or(ci.line, |needs| needs.line),
                format!(
                    "the `{CI}` job doesn't need `{name}`: add it to `needs`, or list it in {}'s \
                     `ci-watchers` if it watches `{CI}` from outside",
                    config::PATH
                ),
            ));
        }
        found
    }

    /// The fix of a missing `merge_group` trigger, when `on:` is a mapping
    /// on its own line.
    fn merge_group_fix(&self) -> Option<Fix> {
        let mapping = self
            .document
            .get("on")
            .is_some_and(|on| !on.entries().is_empty());
        if self.triggers().contains(&"merge_group") || !mapping {
            return None;
        }
        let index = self
            .text
            .lines()
            .position(|line| line.trim_end() == "on:")?;
        Some(Fix::lines(
            PATH,
            "run CI on `merge_group`".to_owned(),
            index + 1..index + 2,
            "on:\n  merge_group:".to_owned(),
        ))
    }
}

impl Repository {
    /// Where the CI workflow breaks the standard's shape, or a missing one:
    /// nothing for one that doesn't parse, which is `config-syntax`'s.
    pub(super) fn ci_shape(&self) -> Checked {
        if self.unreadable.contains(PATH) {
            return Checked::default();
        }
        let Some(ci) = self
            .workflows
            .iter()
            .find(|workflow| workflow.path == Path::new(PATH))
        else {
            return vec![Finding {
                path: PATH.into(),
                line: 1,
                message: format!("no {PATH}: add the CI workflow, with a `{CI}` job"),
            }]
            .into();
        };
        let watchers = &self.config.ci_watchers;
        let stale = watchers
            .iter()
            .filter(|watcher| ci.job(&watcher.value).is_none())
            .map(|watcher| Finding {
                path: config::PATH.into(),
                line: watcher.line,
                message: format!(
                    "`ci-watchers` lists `{}`, which is no job of {PATH}: remove it",
                    watcher.value
                ),
            });
        Checked {
            findings: ci
                .shape(watchers)
                .into_iter()
                .map(|(line, message)| Finding {
                    path: PATH.into(),
                    line,
                    message,
                })
                .chain(stale)
                .collect(),
            fixes: ci.merge_group_fix().into_iter().collect(),
        }
    }
}
