//! `recipes-only`: T3 Code and CI run the justfile's recipes rather than
//! repeating their commands.

use std::collections::BTreeSet;

use super::shell::Command;
use super::t3;
use super::{Finding, Repository};
use crate::config;

impl Repository {
    /// A finding for each `t3.json` script that doesn't run `just` first,
    /// each line of a workflow's or action's `run:` with a command that runs
    /// `cargo` unless `cargo-in-ci` lists the whole line, and each listed
    /// line no `run:` holds.
    pub(super) fn recipes_only(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        if let Some(t3) = &self.t3 {
            findings.extend(
                t3.scripts
                    .iter()
                    .filter(|script| {
                        Command::script(&script.command)
                            .first()
                            .is_none_or(|command| command.runs("just").is_none())
                    })
                    .map(|script| Finding {
                        path: t3::PATH.into(),
                        line: t3.line(script),
                        message: format!(
                            "`{}` isn't a recipe: add it to the justfile, and run it with `just`",
                            script.command
                        ),
                    }),
            );
        }
        let allowed = &self.config.cargo_in_ci;
        let mut used = vec![false; allowed.len()];
        for workflow in &self.workflows {
            for run in workflow.steps().filter_map(|step| step.get("run")) {
                let lines = run.lines();
                let cargo: BTreeSet<usize> = Command::script(run.as_str().unwrap_or_default())
                    .iter()
                    .filter(|command| command.runs("cargo").is_some())
                    .filter_map(|command| Some(command.words().first()?.line))
                    .collect();
                for &(line, command) in cargo.iter().filter_map(|line| lines.get(line - 1)) {
                    let command = command.trim();
                    match allowed.iter().position(|listed| listed.value == command) {
                        Some(index) => used[index] = true,
                        None => findings.push(Finding {
                            path: workflow.path.clone(),
                            line,
                            message: format!(
                                "`{command}` runs Cargo rather than a recipe: run a recipe of the \
                             justfile, or list the line in {}'s `cargo-in-ci` if no recipe fits",
                                config::PATH
                            ),
                        }),
                    }
                }
            }
        }
        findings.extend(
            allowed
                .iter()
                .zip(used)
                .filter(|(_, used)| !used)
                .map(|(listed, _)| Finding {
                    path: config::PATH.into(),
                    line: listed.line,
                    message: format!(
                        "`cargo-in-ci` lists `{}`, which no workflow runs: remove it",
                        listed.value
                    ),
                }),
        );
        findings
    }
}
