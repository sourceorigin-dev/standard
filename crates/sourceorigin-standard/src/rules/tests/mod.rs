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
mod crate_readme;
mod deny_config;
mod docs_check;
mod docs_images;
mod docs_summary;
mod duplicate_items;
mod dylint_lints;
mod errors_module;
mod fix;
mod framework;
mod generated_lints;
mod inline_limits;
mod inline_tests;
mod job_timeouts;
mod layout;
mod lint_crates;
mod msrv;
mod nextest_config;
mod no_json_macro;
mod owned_literals;
mod parent_mod_rs;
mod pr_template;
mod recipes;
mod recipes_only;
mod report;
mod route_literals;
mod rustfmt_config;
mod safety_section;
mod scheduled_audit;
mod skills;
mod t3_setup;
mod test_sleeps;
mod toolchain;
mod tracing_fields;
mod unit_error;
mod unsafe_modules;
mod wording;
mod workflow_permissions;
mod workspace_dependencies;
mod workspace_lints;
mod workspace_manifest;
mod workspaces;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::{Fix, Loaded, Rule};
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

    /// Adds, in `dir`, a Dylint library that is a workspace of its own,
    /// locked, whose one UI case, `ui/case.rs`, is `case`.
    fn add_dylint_library(&self, dir: &str, case: &str) -> &Self {
        let manifest = format!("{dir}/Cargo.toml");
        self.write(
            &manifest,
            "[package]\nname = \"lints\"\nedition = \"2024\"\n\n[[example]]\nname = \"case\"\n\
             path = \"ui/case.rs\"\n\n[dev-dependencies]\ndylint_testing = { path = \"testing\" }\n\n\
             [workspace]\n",
        )
        .write(&format!("{dir}/src/lib.rs"), "")
        .write(&format!("{dir}/ui/case.rs"), case)
        .write(
            &format!("{dir}/testing/Cargo.toml"),
            "[package]\nname = \"dylint_testing\"\nedition = \"2024\"\n",
        )
        .write(&format!("{dir}/testing/src/lib.rs"), "")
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
        crate::File(&self.0.root().join(path))
            .required_text()
            .expect("the file is read")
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

    /// Makes the fixes of `rule`, or every fix through [`super::fix`], and
    /// returns what each changed. Panics unless every file still parses, no
    /// fix it made is left to make, and [`Reported::broken`] finds nothing.
    /// A fix may reveal a violation in a file it didn't touch, or another
    /// fix for a second pass, such as a deviation it leaves stale.
    fn fix_checked(&self, rule: Option<Rule>) -> Vec<String> {
        let root = self.0.root();
        let before = super::Repository::load(root).expect("the repository loads");
        let rules = if rule.is_some() {
            rule.as_slice()
        } else {
            Rule::ALL
        };
        let fixes: Vec<(Rule, Fix)> = match &before {
            Loaded::Repository(repository) => rules
                .iter()
                .flat_map(|&rule| {
                    repository
                        .fixes_of(rule)
                        .into_iter()
                        .map(move |fix| (rule, fix))
                })
                .collect(),
            Loaded::Unreadable(_) => {
                assert_eq!(rule, None, "the repository loads");
                Vec::new()
            }
        };
        let resolved: BTreeSet<(Rule, PathBuf)> = fixes
            .iter()
            .flat_map(|(rule, fix)| fix.touched().map(|path| (*rule, path.to_owned())))
            .collect();
        let made = if rule.is_some() {
            let mut fixes: Vec<Fix> = fixes.into_iter().map(|(_, fix)| fix).collect();
            Fix::apply_all(root, &mut fixes).expect("the fixes are made");
            fixes
        } else {
            super::fix(root).expect("the fixes are made")
        };
        let made: Vec<String> = made.iter().map(ToString::to_string).collect();
        let after = super::Repository::load(root).expect("the repository loads");
        let again: Vec<String> = match (&before, &after) {
            (Loaded::Repository(_), Loaded::Unreadable(_)) => {
                panic!("{made:?} broke a file: {:?}", after.violations())
            }
            (_, Loaded::Repository(repository)) => rules
                .iter()
                .flat_map(|&rule| repository.fixes_of(rule))
                .map(|fix| fix.to_string())
                .filter(|fix| made.contains(fix))
                .collect(),
            (Loaded::Unreadable(_), Loaded::Unreadable(_)) => Vec::new(),
        };
        assert_eq!(again, Vec::<String>::new(), "fixes left after {made:?}");
        let broken = Reported::of(&before).broken(&Reported::of(&after), &resolved);
        assert_eq!(broken, Vec::<String>::new(), "violations left by {made:?}");
        made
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

/// Each rule's violations in each file, as how often it reports each
/// message there. Lines are left out, as a fix moves them.
#[derive(Default)]
struct Reported(BTreeMap<(Rule, PathBuf), BTreeMap<String, usize>>);

impl Reported {
    fn of(loaded: &Loaded) -> Self {
        let mut reported = Self::default();
        for violation in loaded.violations() {
            *reported
                .0
                .entry((violation.rule, violation.path))
                .or_default()
                .entry(violation.message)
                .or_default() += 1;
        }
        reported
    }

    /// What fixing `resolved`, each rule and a file one of its fixes
    /// touched, broke, from these violations before to those `after`: a
    /// message of such a rule in such a file, or of `config-syntax` or
    /// `rust-syntax` anywhere, reported more often than before, and such a
    /// rule and file whose violations didn't drop.
    fn broken(&self, after: &Self, resolved: &BTreeSet<(Rule, PathBuf)>) -> Vec<String> {
        let none = BTreeMap::new();
        let syntax = after
            .0
            .keys()
            .filter(|(rule, _)| matches!(rule, Rule::ConfigSyntax | Rule::RustSyntax));
        let checked: BTreeSet<&(Rule, PathBuf)> = resolved.iter().chain(syntax).collect();
        let mut broken = Vec::new();
        for pair in checked {
            let (rule, path) = pair;
            let was = self.0.get(pair).unwrap_or(&none);
            let now = after.0.get(pair).unwrap_or(&none);
            broken.extend(
                now.iter()
                    .filter(|&(message, count)| count > was.get(message).unwrap_or(&0))
                    .map(|(message, _)| {
                        format!("{}: [{}] new: {message}", path.display(), rule.name())
                    }),
            );
            let total = |messages: &BTreeMap<String, usize>| messages.values().sum::<usize>();
            if resolved.contains(pair) && total(was) > 0 && total(now) >= total(was) {
                broken.push(format!(
                    "{}: [{}] not resolved: {:?}",
                    path.display(),
                    rule.name(),
                    now.keys().collect::<Vec<_>>()
                ));
            }
        }
        broken
    }
}

/// The standard's lint block, which every fixture workspace sets, loading
/// the standard's Dylint lints.
const LINTS: &str = "[workspace.metadata.dylint]
libraries = []

[workspace.lints.rust]
unsafe_code = \"warn\"
missing_docs = \"warn\"
unexpected_cfgs = { level = \"warn\", check-cfg = [\"cfg(dylint_lib, values(any()))\"] }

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
trivially_copy_pass_by_ref = \"allow\"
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
