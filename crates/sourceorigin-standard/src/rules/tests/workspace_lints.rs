use super::{Fixture, INHERITS};
use crate::rules::Rule;

impl Fixture {
    /// Adds the crate `core`, and makes the workspace's lint block `lints`.
    fn with_lints(&self, lints: &str) -> &Self {
        self.add_crate("core", INHERITS).write(
            "Cargo.toml",
            &format!("[workspace]\nmembers = [\"crates/*\"]\n\n{lints}"),
        )
    }
}

#[test]
fn crates_inherit_the_workspace_lints() {
    let fixture = Fixture::new();
    fixture
        .add_crate("inherits", INHERITS)
        .add_crate("none", "")
        .add_crate("own", "\n[lints.rust]\nunsafe_code = \"allow\"\n");
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "crates/none/Cargo.toml:1: no `[lints]`: add `[lints] workspace = true` \
             (workspace-lints)",
            "crates/own/Cargo.toml:5: `[lints]` declares the crate's own lints: move them to \
             `[workspace.lints]`, and inherit those with `workspace = true` (workspace-lints)",
        ]
    );
}

#[test]
fn every_required_lint_warns_and_others_warn_or_allow() {
    let fixture = Fixture::new();
    let lints = super::LINTS
        .replace("unsafe_code = \"warn\"", "unsafe_code = \"forbid\"")
        .replace("missing_docs = \"warn\"", "missing_docs = \"allow\"")
        .replace(
            "pedantic = { level = \"warn\", priority = -1 }",
            "pedantic = { level = \"deny\", priority = -1 }",
        )
        .replace(
            "panic = \"warn\"\n",
            "module_name_repetitions = \"allow\"\n",
        );
    fixture.with_lints(&lints);
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:1: the standard requires `panic = \"warn\"` in \
             `[workspace.lints.clippy]` (workspace-lints)",
            "Cargo.toml:8: `unsafe_code` is `forbid`: make it `warn`, which `-D warnings` makes \
             an error (workspace-lints)",
            "Cargo.toml:9: `missing_docs` is `allow`, but the standard requires it: make it \
             `warn` (workspace-lints)",
            "Cargo.toml:14: `clippy::pedantic` is `deny`: make it `warn`, which `-D warnings` \
             makes an error (workspace-lints)",
        ]
    );
}

#[test]
fn fix_adds_each_required_lint_the_workspace_lacks() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.lints.rust]\nunsafe_code = \"warn\"\n",
    );
    fixture.fix_rule(Rule::WorkspaceLints);
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        Vec::<String>::new()
    );
    let manifest = fixture.read("Cargo.toml");
    assert!(
        manifest
            .contains("\n[workspace.lints.clippy]\nall = { level = \"warn\", priority = -1 }\n"),
        "{manifest}"
    );
}

#[test]
fn a_missing_group_names_the_priority_its_fix_writes() {
    let fixture = Fixture::new();
    let lints = super::LINTS.replace("all = { level = \"warn\", priority = -1 }\n", "");
    fixture.add_crate("core", INHERITS).write(
        "Cargo.toml",
        &format!("[workspace]\nmembers = [\"crates/*\"]\n\n{lints}"),
    );
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:1: the standard requires `all = { level = \"warn\", priority = -1 }` in \
             `[workspace.lints.clippy]` (workspace-lints)"
        ]
    );
    fixture.fix_rule(Rule::WorkspaceLints);
    assert_eq!(fixture.violations(Rule::WorkspaceLints), [] as [&str; 0]);
    let manifest = fixture.read("Cargo.toml");
    assert!(
        manifest.contains("\nall = { level = \"warn\", priority = -1 }\n"),
        "{manifest}"
    );
}

#[test]
fn a_group_sits_at_a_negative_priority_which_fix_sets_to_minus_one() {
    let fixture = Fixture::new();
    let lints = super::LINTS
        .replace("all = { level = \"warn\", priority = -1 }\n", "")
        .replace(
            "pedantic = { level = \"warn\", priority = -1 }",
            "pedantic = \"deny\"",
        );
    fixture.add_crate("core", INHERITS).write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"crates/*\"]\n\n{lints}\n[workspace.lints.clippy.all]\nlevel = \
             \"warn\"\n"
        ),
    );
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:13: `clippy::pedantic` is `deny`: make it `warn`, which `-D warnings` \
             makes an error (workspace-lints)",
            "Cargo.toml:13: `clippy::pedantic` has priority 0: give it a negative priority, such \
             as `priority = -1`, so a single lint can override it without failing Clippy's \
             `lint_groups_priority` (workspace-lints)",
            "Cargo.toml:27: `clippy::all` has priority 0: give it a negative priority, such as \
             `priority = -1`, so a single lint can override it without failing Clippy's \
             `lint_groups_priority` (workspace-lints)",
        ]
    );
    fixture.fix_rule(Rule::WorkspaceLints);
    assert_eq!(fixture.violations(Rule::WorkspaceLints), [] as [&str; 0]);
    let manifest = fixture.read("Cargo.toml");
    assert!(
        manifest.contains("\npedantic = { level = \"warn\", priority = -1 }\n")
            && manifest
                .contains("\n[workspace.lints.clippy.all]\nlevel = \"warn\"\npriority = -1\n"),
        "{manifest}"
    );
}

#[test]
fn fix_lays_out_a_group_table_it_adds_the_priority_to_and_spares_one_below_minus_one() {
    let fixture = Fixture::new();
    let lints = super::LINTS
        .replace(
            "all = { level = \"warn\", priority = -1 }",
            "all = { level = \"warn\", priority = -2 }",
        )
        .replace(
            "pedantic = { level = \"warn\", priority = -1 }",
            "pedantic = { level = \"deny\" }",
        );
    fixture.add_crate("core", INHERITS).write(
        "Cargo.toml",
        &format!("[workspace]\nmembers = [\"crates/*\"]\n\n{lints}"),
    );
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:14: `clippy::pedantic` is `deny`: make it `warn`, which `-D warnings` \
             makes an error (workspace-lints)",
            "Cargo.toml:14: `clippy::pedantic` has priority 0: give it a negative priority, such \
             as `priority = -1`, so a single lint can override it without failing Clippy's \
             `lint_groups_priority` (workspace-lints)",
        ]
    );
    fixture.fix_rule(Rule::WorkspaceLints);
    assert_eq!(fixture.violations(Rule::WorkspaceLints), [] as [&str; 0]);
    let manifest = fixture.read("Cargo.toml");
    assert!(
        manifest.contains(
            "\nall = { level = \"warn\", priority = -2 }\npedantic = { level = \"warn\", \
             priority = -1 }\n"
        ),
        "{manifest}"
    );
}

#[test]
fn a_turned_off_lint_is_allow_and_counts_against_no_budget() {
    let fixture = Fixture::new();
    let lints = super::LINTS.replace(
        "too_many_lines = \"allow\"",
        "too_many_lines = { level = \"warn\", priority = 1 }",
    );
    fixture.with_lints(&lints);
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:25: `clippy::too_many_lines` is `warn`, but the standard sets no cap on \
             a function's length: make it `allow` (workspace-lints)"
        ]
    );
    fixture.fix_rule(Rule::WorkspaceLints);
    assert_eq!(fixture.violations(Rule::WorkspaceLints), [] as [&str; 0]);
    assert_eq!(fixture.violations(Rule::Budget), [] as [&str; 0]);
    let manifest = fixture.read("Cargo.toml");
    assert!(
        manifest.contains("too_many_lines = { level = \"allow\", priority = 1 }"),
        "{manifest}"
    );
}

#[test]
fn fix_adds_a_turned_off_lint_at_allow() {
    let fixture = Fixture::new();
    let lints = super::LINTS.replace("too_many_lines = \"allow\"\n", "");
    fixture.with_lints(&lints);
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:1: `clippy::too_many_lines` is unset, but the standard sets no cap on a \
             function's length: add `too_many_lines = \"allow\"` to `[workspace.lints.clippy]` \
             (workspace-lints)"
        ]
    );
    fixture.fix_rule(Rule::WorkspaceLints);
    assert_eq!(fixture.violations(Rule::WorkspaceLints), [] as [&str; 0]);
}

#[test]
fn a_workspace_without_dylint_still_turns_off_what_no_dylint_lint_replaces() {
    let fixture = Fixture::new();
    let lints = super::LINTS
        .replace("[workspace.metadata.dylint]\nlibraries = []\n\n", "")
        .replace("too_many_lines = \"allow\"\n", "")
        .replace("self_named_module_files = \"allow\"\n", "")
        .replace("expect_used = \"allow\"", "expect_used = \"warn\"");
    fixture.with_lints(&lints);
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:1: `clippy::too_many_lines` is unset, but the standard sets no cap on a \
             function's length: add `too_many_lines = \"allow\"` to `[workspace.lints.clippy]` \
             (workspace-lints)",
            "Cargo.toml:1: `clippy::self_named_module_files` is unset, but the standard replaces \
             it with the rule `parent-mod-rs`, which passes a `foo.rs` whose only child modules \
             are tests: add `self_named_module_files = \"allow\"` to `[workspace.lints.clippy]` \
             (workspace-lints)",
        ]
    );
}

#[test]
fn a_lint_a_dylint_lint_replaces_is_allow_with_dylint_and_required_without() {
    let fixture = Fixture::new();
    let lints = super::LINTS.replace("expect_used = \"allow\"\n", "");
    fixture.with_lints(&lints);
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:1: `clippy::expect_used` is unset, but the standard replaces it with the \
             Dylint lint `expect_used`, which spares a write into a `String`, which can't fail: \
             add `expect_used = \"allow\"` to `[workspace.lints.clippy]` (workspace-lints)"
        ]
    );
    let without_dylint = Fixture::new();
    without_dylint
        .with_lints(&lints.replace("[workspace.metadata.dylint]\nlibraries = []\n\n", ""));
    assert_eq!(
        without_dylint.violations(Rule::WorkspaceLints),
        [
            "Cargo.toml:1: the standard requires `expect_used = \"warn\"` in \
             `[workspace.lints.clippy]` (workspace-lints)"
        ]
    );
}
