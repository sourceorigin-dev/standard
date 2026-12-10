//! `check-changed`: CI's quick checks, for only what changed since the
//! merge base with a branch, counting uncommitted and untracked files.
//!
//! It reads the jobs of `.github/workflows/ci.yml`, the filters of
//! `.github/filters.yml` that start each, and the `just` recipes each runs.
//! [`Ci::run`] runs the recipes of the jobs the changed paths start, but
//! those whose step's own `if:` the change doesn't meet, each on the whole
//! workspace unless the repository's [`Ci`] table gives it another [`Run`],
//! and lists the jobs that run no recipe as left to CI.
//! [`Ci::check_workflow`] fails when it can't follow the workflow.

mod change;
mod filters;
mod modules;
#[cfg(test)]
mod tests;
mod workflow;

use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;
use std::process::ExitCode;

use crate::config::{Builds, Config, ConfigError};
use crate::metadata::{Metadata, MetadataError};
use crate::noun::Noun;
use crate::workspace::Workspace;
use crate::{CommandError, JustDumpError, ReadError};
use change::{Outcome, Scope, Step};
use filters::Filters;
use modules::{Called, Modules};
use workflow::Workflow;

/// The branch a change merges into, unless the developer names another.
pub const DEFAULT_BASE: &str = "origin/main";

/// What `check-changed` counts when it lists the change.
const PATHS: Noun = Noun {
    one: "path",
    many: "paths",
};

/// How a repository's `check-changed` runs the recipes the jobs of
/// `.github/workflows/ci.yml` run: each as `just <recipe>` on the whole
/// workspace, in the workflow's order, but those this table gives.
#[derive(Clone, Copy, Debug)]
pub struct Ci {
    /// The recipes that run otherwise than as `just <recipe>` on the whole
    /// workspace, each once across every job: those CI passes arguments,
    /// and those with another [`Run`].
    pub recipes: &'static [Recipe],
}

/// A recipe the jobs of `ci.yml` run, and how [`Ci::run`] runs it, in every
/// job that runs it, whatever arguments CI passes it.
#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    /// The command that runs it here on the whole workspace, such as
    /// `["just", "lint"]` or `["just", "publish", "--dry-run"]`, naming it
    /// by its path through the justfile's modules, such as
    /// `["just", "web", "test"]`.
    pub command: &'static [&'static str],
    /// Where it runs, and on which crates.
    pub run: Run,
}

/// Where a recipe runs, and on which crates.
#[derive(Clone, Copy, Debug)]
pub enum Run {
    /// Here, on the whole workspace, whatever changed. A recipe the table
    /// doesn't give runs so already: this is for giving the local command
    /// of one CI passes arguments, such as `["just", "doc-test"]` for CI's
    /// `just doc-test ${{ … }}`.
    Workspace,
    /// Here, on the crates the change reaches, passed as
    /// `--package=<crate>` arguments; only those with a library when
    /// `libraries_only`, as doc tests need one.
    Crates {
        /// Whether to pass only the crates with a library.
        libraries_only: bool,
    },
    /// Here, on the whole workspace, when the change reaches one of these
    /// crates, as for a check of files generated from them.
    Only(&'static [&'static str]),
    /// Only in CI, for this reason, such as a slow job or a tool a developer
    /// may lack. `check-changed` prints the command.
    InCi(&'static str),
}

/// Why `check-changed` couldn't decide or run the checks.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file it reads is missing, couldn't be read, or isn't UTF-8 text.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// A file it reads isn't valid YAML.
    #[error("parse {file}")]
    Yaml {
        /// The file, from the repository's root.
        file: &'static str,
        /// Where and why parsing failed.
        #[source]
        source: yaml_rust2::ScanError,
    },
    /// `just --dump --dump-format json` couldn't list the justfile's
    /// modules and recipes.
    #[error(transparent)]
    JustDump(#[from] JustDumpError),
    /// A file it reads isn't shaped as GitHub or paths-filter expect.
    #[error("{file}: expected {expected}")]
    Shape {
        /// The file, from the repository's root.
        file: &'static str,
        /// What it expected to find.
        expected: &'static str,
    },
    /// A filter holds something `check-changed` can't match as paths-filter
    /// does, such as a map from change types to globs, or an extglob.
    #[error("{}: filter `{filter}`: unsupported {item}", filters::PATH)]
    Unsupported {
        /// The filter's name.
        filter: String,
        /// What it holds.
        item: String,
    },
    /// A filter's glob is invalid.
    #[error("{}: filter `{filter}`", filters::PATH)]
    Glob {
        /// The filter's name.
        filter: String,
        /// Which glob, and why.
        #[source]
        source: globset::Error,
    },
    /// The `changes` job's paths-filter step reads other filters than
    /// `.github/filters.yml`, such as ones written inline.
    #[error(
        "{}: the `changes` job's paths-filter step must read `filters: {}`",
        workflow::PATH,
        filters::PATH
    )]
    InlineFilters,
    /// The paths-filter step names a `predicate-quantifier` it doesn't
    /// support.
    #[error("{}: unknown predicate-quantifier `{found}`", workflow::PATH)]
    UnknownQuantifier {
        /// The quantifier.
        found: String,
    },
    /// `check-changed` can't follow `.github/workflows/ci.yml` with the
    /// xtask's [`Ci`] table.
    #[error("check-changed can't follow {}:{}", workflow::PATH, Drifts(.0))]
    Drift(Vec<Drift>),
    /// The table or `standard.toml` names a crate that isn't in the
    /// workspace.
    #[error("the xtask's CI table or standard.toml names `{name}`, which is no workspace crate")]
    UnknownCrate {
        /// The crate's name.
        name: String,
    },
    /// `standard.toml`, which says which crates build others, couldn't be
    /// loaded.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The merge base with the branch couldn't be found, as when it hasn't
    /// been fetched.
    #[error("find the merge base of HEAD and {base}: fetch it, or name another branch")]
    MergeBase {
        /// The branch.
        base: String,
        /// Why git couldn't find it.
        #[source]
        source: CommandError,
    },
    /// `cargo metadata` couldn't describe the workspace.
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    /// A command failed.
    #[error(transparent)]
    Command(#[from] CommandError),
}

/// A way `check-changed` can't follow `.github/workflows/ci.yml` with a
/// [`Ci`] table.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Drift {
    /// The table gives a [`Run`] to a recipe no job runs.
    #[error("the table's `{}` is no recipe a job runs", .recipe.join(" "))]
    Unused {
        /// The recipe's command in the table.
        recipe: &'static [&'static str],
    },
    /// The table gives one recipe twice.
    #[error("the table gives `just {recipe}` twice")]
    Twice {
        /// The recipe's path through the justfile's modules.
        recipe: String,
    },
    /// A job passes arguments to a recipe the table doesn't give, so
    /// `check-changed` can't tell which command to run here: the table
    /// states it, even when it runs on the whole workspace.
    #[error("job `{job}` passes arguments to `just {recipe}`: give its local command in the table")]
    Arguments {
        /// The job's key, and its matrix leg's name, such as `rust (lint)`.
        job: String,
        /// The recipe's path through the justfile's modules.
        recipe: String,
    },
    /// A job's `run:` script runs `just` with no recipe `check-changed` can
    /// read (an expression such as `${{ matrix.recipe }}`, a flag, a quoted
    /// word, a word that is neither a recipe nor a module of the justfile, or
    /// none), runs `just` in a `working-directory` other than `.`, or runs a
    /// command that is an expression, such as `${{ matrix.run }}` with no
    /// matrix entry holding `run`, or whose matrix holds more than a
    /// non-empty `include`, or after `&&` or an assignment. Or a job calling a
    /// recipe has an `if:` other than `changes` outputs compared with `'true'`
    /// and joined by `||`, `github.event_name != 'push'`, or both joined by
    /// `&&`, such as one negating an output.
    #[error("job `{job}` has `{script}`, which check-changed can't read")]
    Unreadable {
        /// The job's key, and its matrix leg's name, such as `rust (lint)`.
        job: String,
        /// The line of the `run:` script it can't read, or its `if:` as
        /// `if: <expression>`.
        script: String,
    },
    /// A job's `if:`, or one of its steps', reads an output the `changes`
    /// job doesn't set.
    #[error("job `{job}` reads `needs.changes.outputs.{output}`, which `changes` doesn't set")]
    UnknownOutput {
        /// The job's key, and its matrix leg's name, such as `rust (lint)`.
        job: String,
        /// The output's name.
        output: String,
    },
    /// An output of the `changes` job reads a filter `.github/filters.yml`
    /// doesn't have.
    #[error(
        "the `changes` output `{output}` reads the filter `{filter}`, which {} doesn't have",
        filters::PATH
    )]
    UnknownFilter {
        /// The output's name.
        output: String,
        /// The filter's name.
        filter: String,
    },
}

/// Drifts as an error lists them, one per line.
struct Drifts<'a>(&'a [Drift]);

impl fmt::Display for Drifts<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|drift| write!(f, "\n  - {drift}"))
    }
}

/// Filter names as a sentence lists them, `every change` when there are
/// none.
struct Names<'a>(&'a BTreeSet<String>);

impl fmt::Display for Names<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("every change");
        }
        for (index, name) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(" or ")?;
            }
            write!(f, "`{name}`")?;
        }
        Ok(())
    }
}

impl Ci {
    /// Runs the checks the change since the merge base of HEAD and `base`
    /// needs, from `root`, the repository's root, printing each step and a
    /// summary, and returns [`ExitCode::FAILURE`] when a check failed. A
    /// failed check skips the rest of its job, as in CI; other jobs, and
    /// other legs of a matrix job, still run. The summary lists each job but
    /// `changes` that runs no `just` recipe as left to CI.
    ///
    /// # Errors
    ///
    /// When a file it reads is missing or malformed, it can't follow the
    /// workflow ([`Error::Drift`]), or a command can't run.
    pub fn run(&self, root: &Path, base: &str) -> Result<ExitCode, Error> {
        let (workflow, filters) = self.load(root)?;
        let workspace = Workspace::new(root);
        let (merge_base, paths) = workspace.changed_paths(base)?;
        if paths.is_empty() {
            println!("Nothing changed since {merge_base}, the merge base with {base}.");
            return Ok(ExitCode::SUCCESS);
        }
        let metadata = Metadata::load(workspace)?;
        let builds = Config::load(root)?.check_changed.builds;
        self.check_crates(&metadata, &builds)?;

        let matched = filters.matching(&paths);
        println!(
            "{} changed since {merge_base}, the merge base with {base}, matching: {}.",
            PATHS.count(paths.len()),
            if matched.is_empty() {
                "no filter".to_owned()
            } else {
                matched.iter().cloned().collect::<Vec<_>>().join(", ")
            }
        );
        let mut steps = Vec::new();
        for job in &workflow.jobs {
            let trigger = workflow.condition(&job.outputs);
            let scope = trigger.holds(&matched).then(|| {
                let covered = paths.iter().filter(|path| trigger.covers(&filters, path));
                Scope::new(&metadata, &builds, covered)
            });
            let mut recipes: Vec<_> = job
                .calls
                .iter()
                .map(|call| {
                    let (command, run) = self.recipe(&call.recipe, &workflow.modules);
                    (command, run, workflow.condition(&call.outputs))
                })
                .collect();
            if recipes.is_empty() {
                recipes.push((
                    Vec::new(),
                    Run::InCi("no `just` recipe"),
                    workflow.condition(&BTreeSet::new()),
                ));
            }
            if let Some(scope) = &scope
                && recipes.iter().any(|(_, run, _)| run.scoped())
            {
                println!("{}: {scope}.", job.id);
            }
            let mut failed: Option<String> = None;
            for (command, run, condition) in recipes {
                let scope = match (&scope, &failed) {
                    (None, _) => Err(format!("no change matches {trigger}")),
                    (Some(_), Some(first)) => Err(format!("`{first}` failed before it")),
                    (Some(_), None) if !condition.holds(&matched) => {
                        Err(format!("no change matches {condition}"))
                    }
                    (Some(scope), None) => Ok(scope),
                };
                let mut step = Step::plan(&job.id, command, run, scope);
                step.run(workspace)?;
                if step.outcome == Outcome::Failed {
                    failed = Some(step.command.join(" "));
                }
                steps.push(step);
            }
        }

        println!("\nSummary:");
        for step in &steps {
            println!("{step}");
        }
        if steps
            .iter()
            .any(|step| matches!(step.outcome, Outcome::LeftToCi(_)))
        {
            println!(
                "\nCI runs the checks left to it. Run one here, with its command above, \
                 when the change risks breaking it."
            );
        }
        Ok(
            if steps.iter().any(|step| step.outcome == Outcome::Failed) {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            },
        )
    }

    /// Checks that `check-changed` can follow `ci.yml` and `filters.yml`
    /// under `root` with the table: every `if:` reads only outputs `changes`
    /// sets, built from filters `filters.yml` has, every job calling a recipe
    /// has an `if:` it can read, every `just` call reads as a recipe run from
    /// the root, every command that is an expression reads as a matrix
    /// script, every recipe given arguments is in the table, and every recipe
    /// of the table is one a job runs, given once; each [`Drift`] says how. A
    /// repository calls it from a unit test; [`Ci::run`] checks it too.
    ///
    /// # Errors
    ///
    /// [`Error::Drift`] listing every problem, or a file's load error.
    pub fn check_workflow(&self, root: &Path) -> Result<(), Error> {
        self.load(root).map(drop)
    }

    /// The workflow under `root`, and its filters, matched as its
    /// paths-filter step matches them, once `check-changed` can follow
    /// them.
    fn load(&self, root: &Path) -> Result<(Workflow, Filters), Error> {
        let workflow = Workflow::load(root)?;
        let filters = Filters::load(root, workflow.quantifier)?;
        let drifts = self.drifts(&workflow, &filters);
        if drifts.is_empty() {
            Ok((workflow, filters))
        } else {
            Err(Error::Drift(drifts))
        }
    }

    /// The ways `check-changed` can't follow `workflow` and `filters` with
    /// the table.
    fn drifts(&self, workflow: &Workflow, filters: &Filters) -> Vec<Drift> {
        let called: BTreeSet<&str> = workflow
            .jobs
            .iter()
            .flat_map(|job| &job.calls)
            .map(|call| call.recipe.as_str())
            .collect();
        let mut given = BTreeSet::new();
        let mut table = Vec::new();
        for recipe in self.recipes {
            match recipe.just(&workflow.modules) {
                Some(path) if called.contains(path.as_str()) => {
                    if !given.insert(path.clone()) {
                        table.push(Drift::Twice { recipe: path });
                    }
                }
                _ => table.push(Drift::Unused {
                    recipe: recipe.command,
                }),
            }
        }
        let mut drifts = Vec::new();
        for job in &workflow.jobs {
            drifts.extend(
                job.reads
                    .iter()
                    .filter(|output| !workflow.outputs.contains_key(*output))
                    .map(|output| Drift::UnknownOutput {
                        job: job.id.clone(),
                        output: output.clone(),
                    }),
            );
            drifts.extend(job.unreadable.iter().map(|script| Drift::Unreadable {
                job: job.id.clone(),
                script: script.clone(),
            }));
            drifts.extend(
                job.calls
                    .iter()
                    .filter(|call| call.arguments && !given.contains(&call.recipe))
                    .map(|call| Drift::Arguments {
                        job: job.id.clone(),
                        recipe: call.recipe.clone(),
                    }),
            );
        }
        for (output, read) in &workflow.outputs {
            drifts.extend(
                read.iter()
                    .filter(|filter| !filters.has(filter))
                    .map(|filter| Drift::UnknownFilter {
                        output: output.clone(),
                        filter: filter.clone(),
                    }),
            );
        }
        drifts.extend(table);
        drifts
    }

    /// The command that runs the recipe at `path` through the justfile's
    /// `modules`, and where: as the table gives it, or else `just <path>`
    /// on the whole workspace.
    fn recipe(&self, path: &str, modules: &Modules) -> (Vec<String>, Run) {
        match self
            .recipes
            .iter()
            .find(|recipe| recipe.just(modules).as_deref() == Some(path))
        {
            Some(recipe) => (
                recipe.command.iter().map(ToString::to_string).collect(),
                recipe.run,
            ),
            None => (
                std::iter::once("just")
                    .chain(path.split(' '))
                    .map(str::to_owned)
                    .collect(),
                Run::Workspace,
            ),
        }
    }

    /// Checks that every crate the table and `builds` name is in the
    /// workspace.
    fn check_crates(&self, metadata: &Metadata, builds: &[Builds]) -> Result<(), Error> {
        let only = self
            .recipes
            .iter()
            .flat_map(|recipe| match recipe.run {
                Run::Only(names) => names,
                Run::Workspace | Run::Crates { .. } | Run::InCi(_) => &[],
            })
            .copied();
        let builds = builds
            .iter()
            .flat_map(|builds| [builds.builder.as_str(), builds.built.as_str()]);
        match only.chain(builds).find(|&name| !metadata.has(name)) {
            Some(name) => Err(Error::UnknownCrate {
                name: name.to_owned(),
            }),
            None => Ok(()),
        }
    }
}

impl Recipe {
    /// The `just` recipe it runs, through the justfile's `modules`, such as
    /// `lint` for `just lint --workspace` or `web test` for `just web test`,
    /// if it runs one.
    fn just(&self, modules: &Modules) -> Option<String> {
        match self.command {
            ["just", words @ ..] => match modules.call(words) {
                Called::Recipe { path, .. } => Some(path),
                Called::Nothing | Called::Unreadable => None,
            },
            _ => None,
        }
    }
}

impl Run {
    /// Whether it depends on the crates a change reaches.
    fn scoped(self) -> bool {
        matches!(self, Self::Crates { .. } | Self::Only(_))
    }
}
