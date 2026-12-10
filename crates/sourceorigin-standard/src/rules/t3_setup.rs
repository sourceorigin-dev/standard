//! `t3-setup`: the build T3 Code starts in each new worktree leaves the
//! machine usable.

use super::t3;
use super::{Finding, Repository};
use crate::shell::Command;

/// What the setup recipe's body holds: a default for the jobs, which a set
/// `CARGO_BUILD_JOBS` overrides, and a low priority.
const JOBS: &str = "${CARGO_BUILD_JOBS:-";
const NICE: &str = "nice -n 10";
/// Or, so that Cargo's `build.jobs` setting isn't overridden either: a check
/// of `cargo config get build.jobs`, which also sees `CARGO_BUILD_JOBS`, and
/// an export of half the cores for when it finds nothing.
const CONFIGURED: &str = "config get build.jobs";
const EXPORT: &str = "export CARGO_BUILD_JOBS=";
const HALF: &str = "/ 2";

impl Repository {
    /// Each script `t3.json` runs on worktree creation that builds without
    /// the low priority and the default jobs in its recipe's body.
    pub(super) fn t3_setup(&self) -> Vec<Finding> {
        let (Some(t3), Some(justfile)) = (&self.t3, &self.justfile) else {
            return Vec::new();
        };
        t3.scripts
            .iter()
            .filter(|script| script.run_on_worktree_create)
            .filter_map(|script| {
                let recipe = Command::script(&script.command)
                    .first()?
                    .runs("just")?
                    .get(1)
                    .filter(|recipe| !recipe.quoted)?
                    .text;
                if !justfile.reaches(recipe, |command| command.runs("cargo").is_some()) {
                    return None;
                }
                let body = justfile.recipes.get(recipe)?.script();
                let holds = |needle: &str| body.lines().any(|line| line.contains(needle));
                let jobs = holds(JOBS)
                    || (holds(CONFIGURED)
                        && body
                            .lines()
                            .any(|line| line.contains(EXPORT) && line.contains(HALF)));
                let limited = jobs && holds(NICE);
                (!limited).then(|| Finding {
                    path: t3::PATH.into(),
                    line: t3.line(script),
                    message: format!(
                        "`just {recipe}` builds on every core at full priority when a worktree \
                         is created: in its body, `export CARGO_BUILD_JOBS=\"{JOBS}$(( ($(nproc) \
                         + 1) / 2 ))}}\"`, or export it only when `cargo {CONFIGURED}` finds \
                         nothing, and run the build with `{NICE}`"
                    ),
                })
            })
            .collect()
    }
}
