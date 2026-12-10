//! `ci-shape`: CI sums its jobs up in one `ci` status, which the merge
//! queue waits on. The `changes` job and its filters are `check-changed`'s
//! drift check's.

use std::collections::BTreeSet;
use std::path::Path;

use super::fix::{Checked, Fix};
use super::workflows::Workflow;
use super::yaml::Node;
use super::{Finding, Repository};

/// The CI workflow, from the repository's root.
const PATH: &str = ".github/workflows/ci.yml";

/// The job summing the others up.
const CI: &str = "ci";

/// The conditions the `ci` job may run on: both run it when a job it needs
/// failed. `${{ !cancelled() }}` also skips it in a cancelled run, such as
/// one a newer run of the same pull request replaced.
const CI_IF: [&str; 2] = ["always()", NOT_CANCELLED];

/// The condition that skips `ci` in a cancelled run, which a fail-fast job
/// makes of a failed one.
const NOT_CANCELLED: &str = "${{ !cancelled() }}";

/// The standard's workflow that cancels a merge group's run at its first
/// failure, as another repository's job names it before the `@` and the
/// commit `actions-pinned` wants.
const FAIL_FAST: &str = "sourceorigin-dev/standard/.github/workflows/fail-fast.yml";

/// The same workflow, as sourceorigin-standard's own CI calls it.
const LOCAL_FAIL_FAST: &str = "./.github/workflows/fail-fast.yml";

/// The crate whose repository calls [`LOCAL_FAIL_FAST`].
const STANDARD: &str = "sourceorigin-standard";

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

    /// Whether `job` calls the standard's fail-fast workflow: from its
    /// repository, or from this one when it is the standard's, `standard`.
    fn fails_fast(job: &Node, standard: bool) -> bool {
        job.get("uses")
            .and_then(Node::as_str)
            .is_some_and(|uses| match uses.split_once('@') {
                Some((workflow, _)) => workflow == FAIL_FAST,
                None => standard && uses == LOCAL_FAIL_FAST,
            })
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
    /// its message. `standard` is whether it is the standard's own, which
    /// calls its fail-fast workflow by path.
    fn shape(&self, standard: bool) -> Vec<(usize, String)> {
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
        let condition = ci.get("if");
        let fail_fast = self
            .jobs()
            .iter()
            .find(|(_, job)| Self::fails_fast(job, standard))
            .and_then(|(name, _)| name.as_str());
        match (condition.and_then(Node::as_str), fail_fast) {
            (Some(text), Some(name)) if text == NOT_CANCELLED => found.push((
                condition.map_or(ci.line, |condition| condition.line),
                format!(
                    "the `{CI}` job runs `if: {text}`, but `{name}` cancels the run at a \
                     failure, which skips `{CI}`, and a skipped required check counts as \
                     passing: run it `if: always()`"
                ),
            )),
            (Some(text), _) if CI_IF.contains(&text) => {}
            _ => found.push((
                ci.line,
                format!(
                    "the `{CI}` job doesn't run `if: always()` or `if: ${{{{ !cancelled() }}}}`: \
                     add one, so a failure upstream fails it"
                ),
            )),
        }
        let needs = ci.get("needs");
        let needed = Self::needs(ci);
        let after = self.after_ci();
        let missing = self
            .jobs()
            .iter()
            .filter(|(_, job)| !Self::fails_fast(job, standard))
            .filter_map(|(name, _)| name.as_str())
            .filter(|&name| !after.contains(name) && !needed.contains(&name));
        for name in missing {
            found.push((
                needs.map_or(ci.line, |needs| needs.line),
                format!(
                    "the `{CI}` job doesn't need `{name}`: add it to `needs`; a job that cancels \
                     the run on a failure calls the standard's fail-fast workflow instead"
                ),
            ));
        }
        let waited_on = self
            .jobs()
            .iter()
            .filter(|(_, job)| Self::fails_fast(job, standard))
            .filter_map(|(name, _)| name.as_str())
            .filter(|name| needed.contains(name));
        for name in waited_on {
            found.push((
                needs.map_or(ci.line, |needs| needs.line),
                format!(
                    "the `{CI}` job needs `{name}`, which runs until `{CI}` starts, so a merge \
                     group that passes waits out its timeout and fails: drop it from `needs`"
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
        Checked {
            findings: ci
                .shape(self.workspace.metadata.has(STANDARD))
                .into_iter()
                .map(|(line, message)| Finding {
                    path: PATH.into(),
                    line,
                    message,
                })
                .collect(),
            fixes: ci.merge_group_fix().into_iter().collect(),
        }
    }
}
