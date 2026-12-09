use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn another_workspace_answers_for_its_own_deny_and_toolchain_files() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            "deny.toml",
            "[licenses]\nallow = [\"MIT\"]\n\n[bans]\nwildcards = \"deny\"\n\n[sources]\n\
             unknown-registry = \"deny\"\nunknown-git = \"deny\"\n",
        )
        .add_workspace("lints", "lints")
        .write(
            "lints/.config/deny.toml",
            "[advisories]\nignore = [\"RUSTSEC-2024-0436\"]\n\n[licenses]\nallow = [\"MIT\"]\n\n\
             [bans]\nwildcards = \"deny\"\n\n[sources]\nunknown-registry = \"deny\"\n\
             unknown-git = \"deny\"\n",
        )
        .write(
            "lints/rust-toolchain.toml",
            "[toolchain]\nchannel = \"nightly-2026-08-20\"\ncomponents = [\"rustfmt\", \"clippy\"]\n",
        )
        .add_workspace("tools/own", "own");
    assert_eq!(
        [Rule::DenyConfig, Rule::Toolchain, Rule::WorkspaceLints]
            .into_iter()
            .flat_map(|rule| fixture.violations(rule))
            .collect::<Vec<_>>(),
        [
            "lints/.config/deny.toml:2: the ignored advisory `RUSTSEC-2024-0436` gives no reason: \
             write it as `{ id = \"RUSTSEC-2024-0436\", reason = \"<why it doesn't apply, and what \
             ends the ignore>\" }` (deny-config)",
            "lints/rust-toolchain.toml:2: the toolchain isn't the `stable` channel: set `channel = \
             \"stable\"`, which rustup keeps current (toolchain)",
        ]
    );
}

#[test]
fn fixing_another_workspace_writes_its_own_root_manifest() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .add_workspace("lints", "lints");
    let manifest = fixture.0.root().join("lints/Cargo.toml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest is read");
    fixture.write(
        "lints/Cargo.toml",
        &text.replace("too_many_lines = \"allow\"\n", ""),
    );
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        [
            "lints/Cargo.toml:1: `clippy::too_many_lines` is unset, but the standard sets no cap \
             on a function's length: add `too_many_lines = \"allow\"` to \
             `[workspace.lints.clippy]` (workspace-lints)"
        ]
    );
    fixture.fix_rule(Rule::WorkspaceLints);
    assert_eq!(
        fixture.violations(Rule::WorkspaceLints),
        Vec::<String>::new()
    );
}
