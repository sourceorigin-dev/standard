use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn cargo_deny_denies_unknown_sources_and_wildcards_and_explains_ignores() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(
        "deny.toml",
        "[advisories]\nignore = [\n    \"RUSTSEC-2026-0001\",\n    \
         { id = \"RUSTSEC-2026-0002\", reason = \"unreachable\" },\n]\n\n[licenses]\nallow = []\n\n\
         [bans]\nwildcards = \"warn\"\n\n[sources]\nunknown-registry = \"deny\"\n",
    );
    assert_eq!(
        fixture.violations(Rule::DenyConfig),
        [
            "deny.toml:3: the ignored advisory `RUSTSEC-2026-0001` gives no reason: write it as \
             `{ id = \"RUSTSEC-2026-0001\", reason = \"<why it doesn't apply, and what ends the \
             ignore>\" }` (deny-config)",
            "deny.toml:7: `[licenses]` allows no license: list the licenses the repository \
             accepts in `allow` (deny-config)",
            "deny.toml:11: `[bans]` doesn't deny `wildcards`: set `wildcards = \"deny\"` \
             (deny-config)",
            "deny.toml:13: `[sources]` doesn't deny `unknown-git`: set `unknown-git = \"deny\"` \
             (deny-config)",
        ]
    );
    fixture.fix_rule(Rule::DenyConfig);
    assert_eq!(fixture.violations(Rule::DenyConfig).len(), 2);
}

#[test]
fn another_workspace_answers_for_its_own_deny_and_toolchain_files() {
    let fixture = Fixture::new();
    let workspace = |name: &str| {
        format!(
            "[package]\nname = \"{name}\"\nedition.workspace = true\n\n[lints]\nworkspace = true\n\n\
             [workspace]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"2024\"\n\n{}",
            super::LINTS
        )
    };
    fixture
        .add_crate("core", INHERITS)
        .write(
            "deny.toml",
            "[licenses]\nallow = [\"MIT\"]\n\n[bans]\nwildcards = \"deny\"\n\n[sources]\n\
             unknown-registry = \"deny\"\nunknown-git = \"deny\"\n",
        )
        .write("lints/Cargo.toml", &workspace("lints"))
        .write("lints/src/lib.rs", "")
        .write(
            "lints/deny.toml",
            "[advisories]\nignore = [\"RUSTSEC-2024-0436\"]\n\n[licenses]\nallow = [\"MIT\"]\n\n\
             [bans]\nwildcards = \"deny\"\n\n[sources]\nunknown-registry = \"deny\"\n\
             unknown-git = \"deny\"\n",
        )
        .write(
            "lints/rust-toolchain.toml",
            "[toolchain]\nchannel = \"nightly-2026-08-20\"\ncomponents = [\"rustfmt\", \"clippy\"]\n",
        )
        .write("tools/own/Cargo.toml", &workspace("own"))
        .write("tools/own/src/lib.rs", "")
        .lock("lints/Cargo.toml")
        .lock("tools/own/Cargo.toml");
    assert_eq!(
        [Rule::DenyConfig, Rule::Toolchain, Rule::WorkspaceLints]
            .into_iter()
            .flat_map(|rule| fixture.violations(rule))
            .collect::<Vec<_>>(),
        [
            "lints/deny.toml:2: the ignored advisory `RUSTSEC-2024-0436` gives no reason: write it \
             as `{ id = \"RUSTSEC-2024-0436\", reason = \"<why it doesn't apply, and what ends \
             the ignore>\" }` (deny-config)",
            "lints/rust-toolchain.toml:2: the toolchain isn't the `stable` channel: set `channel = \
             \"stable\"`, which rustup keeps current (toolchain)",
        ]
    );
}
