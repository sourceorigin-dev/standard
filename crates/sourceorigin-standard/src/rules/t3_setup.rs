//! `t3-setup`: the build T3 Code starts in each new worktree leaves the
//! machine usable.

use std::collections::BTreeSet;

use super::justfile::Justfile;
use super::t3;
use super::{Finding, Repository};
use crate::shell::Command;

/// What the setup recipe's body holds: a default for the jobs, which a set
/// `CARGO_BUILD_JOBS` overrides, and [`NICE`].
const JOBS: &str = "${CARGO_BUILD_JOBS:-";
/// The low priority the setup recipe builds at.
const NICE: &str = "nice -n 10";
/// Or, so that Cargo's `build.jobs` setting isn't overridden either: a check
/// of `cargo config get build.jobs`, which also sees `CARGO_BUILD_JOBS`, and
/// [`EXPORT`] of [`HALF`] the cores for when it finds nothing.
const CONFIGURED: &str = "config get build.jobs";
/// The export of the jobs, for when [`CONFIGURED`] finds none.
const EXPORT: &str = "export CARGO_BUILD_JOBS=";
/// Half the cores, in [`EXPORT`]'s value.
const HALF: &str = "/ 2";

impl Justfile {
    /// Whether `recipe` runs Cargo, in its body, a dependency, or a recipe
    /// its body runs with `just`, even behind another command, as in
    /// `nix develop --command just build`.
    fn builds<'a>(&'a self, recipe: &'a str, seen: &mut BTreeSet<&'a str>) -> bool {
        if !seen.insert(recipe) {
            return false;
        }
        let Some(found) = self.recipes.get(recipe) else {
            return false;
        };
        let body = found.script();
        let commands = Command::script(&body);
        let called: Vec<&'a str> = commands
            .iter()
            .filter_map(|command| command.runs("just")?.get(1).filter(|recipe| !recipe.quoted))
            .filter_map(|recipe| self.recipes.get_key_value(recipe.text))
            .map(|(name, _)| name.as_str())
            .collect();
        commands
            .iter()
            .any(|command| command.runs("cargo").is_some())
            || self
                .dependencies(recipe)
                .into_iter()
                .chain(called)
                .any(|other| self.builds(other, seen))
    }
}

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
                if !justfile.builds(recipe, &mut BTreeSet::new()) {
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
