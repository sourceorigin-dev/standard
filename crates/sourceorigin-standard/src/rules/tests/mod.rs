//! A fixture workspace the rules check, shared by the tests of each rule.

mod actions_pinned;
mod agent_files;
mod agents_md;
mod anyhow_edges;
mod budget;
mod cache_saves;
mod cargo_locked;
mod childless_mod_rs;
mod ci_shape;
mod clippy_config;
mod comments;
mod config_comments;
mod config_syntax;
mod crate_boundaries;
mod deny_config;
mod docs_images;
mod docs_summary;
mod duplicate_items;
mod fix;
mod framework;
mod generated_lints;
mod inline_limits;
mod inline_tests;
mod job_timeouts;
mod layout;
mod nextest_config;
mod no_json_macro;
mod parent_mod_rs;
mod pr_template;
mod recipes;
mod recipes_only;
mod report;
mod route_literals;
mod rustfmt_config;
mod scheduled_audit;
mod skills;
mod t3_setup;
mod test_sleeps;
mod toolchain;
mod tracing_fields;
mod unsafe_modules;
mod wording;
mod workflow_permissions;
mod workspace_dependencies;
mod workspace_lints;
mod workspace_manifest;
mod workspaces;

use std::path::PathBuf;

use super::Rule;
use crate::testing::Repository;

/// A Cargo workspace whose members are `crates/*`, with the crate's skills
/// synced, in a scratch git repository.
struct Fixture(Repository);

impl Fixture {
    fn new() -> Self {
        let repository = Repository::new();
        repository.write(
            "Cargo.toml",
            &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n{LINTS}"),
        );
        for (path, text) in CONFIG {
            repository.write(path, text);
        }
        super::sync_skills(repository.root()).expect("the skills are synced");
        Self(repository)
    }

    /// Adds the library crate `name`, its manifest ending with `manifest`.
    fn add_crate(&self, name: &str, manifest: &str) -> &Self {
        self.write(
            &format!("crates/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\nedition = \"2024\"\n{manifest}"),
        );
        self.write(&format!("crates/{name}/src/lib.rs"), "");
        self
    }

    fn write(&self, path: &str, text: &str) -> &Self {
        self.0.write(path, text);
        self
    }

    /// Adds another workspace in `dir`, locked, whose root manifest is the
    /// compliant library crate `name`.
    fn add_workspace(&self, dir: &str, name: &str) -> &Self {
        let manifest = format!("{dir}/Cargo.toml");
        self.write(
            &manifest,
            &format!(
                "[package]\nname = \"{name}\"\nedition.workspace = true\n\n[lints]\n\
                 workspace = true\n\n[workspace]\nresolver = \"3\"\n\n[workspace.package]\n\
                 edition = \"2024\"\n\n{LINTS}"
            ),
        )
        .write(&format!("{dir}/src/lib.rs"), "")
        .lock(&manifest)
    }

    /// Locks the other workspace whose root manifest is `manifest`, as
    /// `cargo metadata --locked` needs.
    fn lock(&self, manifest: &str) -> &Self {
        std::process::Command::new("cargo")
            .args([
                "generate-lockfile",
                "--offline",
                "--manifest-path",
                manifest,
            ])
            .current_dir(self.0.root())
            .status()
            .expect("cargo locks the other workspace");
        self
    }

    /// The text of the file at `path`, from the root.
    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.root().join(path)).expect("the file is read")
    }

    /// Makes every fix, and returns what each changed. Panics unless the
    /// fixes satisfy their rules, as [`Fixture::fix_checked`] says.
    fn fix(&self) -> Vec<String> {
        self.fix_checked(None)
    }

    /// Removes the file at `path`, such as one of [`CONFIG`].
    fn remove(&self, path: &str) -> &Self {
        std::fs::remove_file(self.0.root().join(path)).expect("the file is removed");
        self
    }

    /// Makes the fixes of `rule` alone. Panics unless they satisfy it, as
    /// [`Fixture::fix_checked`] says.
    fn fix_rule(&self, rule: Rule) -> &Self {
        self.fix_checked(Some(rule));
        self
    }

    /// Makes the fixes of `rule`, or of every rule, and returns what each
    /// changed. Panics unless the rules then have nothing more to fix, and
    /// no rule reports a violation it didn't before in a file it fixed.
    fn fix_checked(&self, rule: Option<Rule>) -> Vec<String> {
        let before = self.reported();
        let rules = if rule.is_some() {
            rule.as_slice()
        } else {
            Rule::ALL
        };
        let resolved: Vec<(Rule, PathBuf)> = self.loaded().map_or_else(Vec::new, |repository| {
            rules
                .iter()
                .flat_map(|&rule| {
                    let fixes = rule.check(&repository).fixes;
                    fixes.into_iter().map(move |fix| (rule, fix.resolves))
                })
                .collect()
        });
        let mut fixes = self.pending(rule);
        super::Fix::apply_all(self.0.root(), &mut fixes).expect("the fixes are made");
        let made: Vec<String> = fixes.iter().map(ToString::to_string).collect();
        let again: Vec<String> = self.pending(rule).iter().map(ToString::to_string).collect();
        assert_eq!(again, Vec::<String>::new(), "fixes left after {made:?}");
        let new: Vec<_> = self
            .reported()
            .into_iter()
            .filter(|(rule, path, _)| resolved.contains(&(*rule, path.clone())))
            .filter(|violation| !before.contains(violation))
            .collect();
        assert_eq!(new, Vec::new(), "violations left by {made:?}");
        made
    }

    /// The fixes `--fix` would make, or those of `rule` alone when given.
    fn pending(&self, rule: Option<Rule>) -> Vec<super::Fix> {
        self.loaded().map_or_else(Vec::new, |repository| {
            rule.map_or_else(|| repository.fixes(), |rule| rule.check(&repository).fixes)
        })
    }

    /// The repository the rules check, unless a file doesn't parse.
    fn loaded(&self) -> Option<Box<super::Repository>> {
        match super::Repository::load(self.0.root()).expect("the repository loads") {
            super::Loaded::Repository(repository) => Some(repository),
            super::Loaded::Unreadable(_) => None,
        }
    }

    /// Every violation, as its rule, file and message, without its line.
    fn reported(&self) -> Vec<(Rule, PathBuf, String)> {
        super::check(self.0.root())
            .expect("the rules run")
            .into_iter()
            .map(|violation| (violation.rule, violation.path, violation.message))
            .collect()
    }

    /// The violations of `rule`, each as `path:line: message (rule)`.
    fn violations(&self, rule: Rule) -> Vec<String> {
        super::check(self.0.root())
            .expect("the rules run")
            .iter()
            .filter(|violation| violation.rule == rule)
            .map(|violation| {
                format!(
                    "{}:{}: {} ({})",
                    violation.path.display(),
                    violation.line,
                    violation.message,
                    rule.name()
                )
            })
            .collect()
    }
}

/// The standard's lint block, which every fixture workspace sets, loading
/// the standard's Dylint lints.
const LINTS: &str = "[workspace.metadata.dylint]
libraries = []

[workspace.lints.rust]
unsafe_code = \"warn\"
missing_docs = \"warn\"

[workspace.lints.clippy]
all = { level = \"warn\", priority = -1 }
pedantic = { level = \"warn\", priority = -1 }
unwrap_used = \"warn\"
expect_used = \"warn\"
panic = \"warn\"
todo = \"warn\"
unimplemented = \"warn\"
dbg_macro = \"warn\"
allow_attributes = \"warn\"
allow_attributes_without_reason = \"warn\"
undocumented_unsafe_blocks = \"warn\"
self_named_module_files = \"allow\"
too_many_lines = \"allow\"
map_err_ignore = \"allow\"
";

/// The configuration files every fixture holds, as the standard has them,
/// so a rule's fixes touch only what a test writes.
const CONFIG: [(&str, &str); 5] = [
    (
        ".cargo/config.toml",
        "[alias]\nxtask = \"run --locked --package xtask --\"\n",
    ),
    (
        "rust-toolchain.toml",
        "[toolchain]\nchannel = \"stable\"\ncomponents = [\"rustfmt\", \"clippy\"]\n",
    ),
    (
        "rustfmt.toml",
        "edition = \"2024\"\nnewline_style = \"Unix\"\nuse_field_init_shorthand = true\n",
    ),
    (
        "clippy.toml",
        "allow-expect-in-tests = true\nallow-panic-in-tests = true\nallow-dbg-in-tests = true\n\
         disallowed-types = [\"std::sync::Mutex\", \"std::sync::RwLock\"]\n",
    ),
    (
        ".github/pull_request_template.md",
        "## What and why\n\n## Testing\n",
    ),
];

/// A manifest tail inheriting the workspace's lints.
const INHERITS: &str = "[lints]\nworkspace = true\n";
