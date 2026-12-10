use super::{Fixture, INHERITS};
use crate::rules::Rule;
use crate::rules::dylint_lints::{DYLINT, NIGHTLY};

/// The fixtures' declaration of the cfg the lints' exceptions use.
const UNEXPECTED_CFGS: &str =
    "unexpected_cfgs = { level = \"warn\", check-cfg = [\"cfg(dylint_lib, values(any()))\"] }\n";

#[test]
fn a_repository_loads_the_lints_declares_their_cfg_and_runs_them_in_ci() {
    let fixture = Fixture::new();
    let unpinned = super::LINTS
        .replace(
            "libraries = []",
            "libraries = [{ git = \"https://github.com/sourceorigin-dev/standard\", rev = \"main\", \
             pattern = \"lints\" }]",
        )
        .replace(UNEXPECTED_CFGS, "");
    fixture
        .add_crate("core", INHERITS)
        .write(
            "Cargo.toml",
            &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n{unpinned}"),
        )
        .write(
            "justfile",
            "lint:\n    # TODO: cargo dylint --all\n    echo cargo dylint\n    \
             cargo clippy --locked -- -D warnings\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  rust:\n    steps:\n      - uses: taiki-e/install-action@v2\n        \
             with:\n          tool: just\n      - run: just lint\n",
        );
    assert_eq!(
        fixture.violations(Rule::DylintLints),
        [
            ".github/workflows/ci.yml:1: no job installs `cargo-dylint`, so none runs the Dylint \
             lints: install it and `dylint-link` at `@6.3.2` in the job that runs the recipe \
             running them, with the `nightly-2026-08-20` toolchain (dylint-lints)",
            "Cargo.toml:5: the workspace doesn't load the standard's Dylint lints: add `{ git = \
             \"https://github.com/sourceorigin-dev/standard\", rev = \"<commit hash>\", pattern = \
             \"lints\" }`, or `tag = \"<tag>\"` in place of `rev`, to `libraries` under \
             `[workspace.metadata.dylint]` (dylint-lints)",
            "Cargo.toml:8: `[workspace.lints.rust]` doesn't set `unexpected_cfgs`, so nothing \
             declares the cfg the Dylint lints' exceptions use: add `unexpected_cfgs = { level = \
             \"warn\", check-cfg = [\"cfg(dylint_lib, values(any()))\"] }` (dylint-lints)",
            "justfile:1: no recipe runs the Dylint lints: run `DYLINT_RUSTFLAGS='-D warnings' \
             cargo dylint --all -- --locked --all-targets` in one, such as `lint` (dylint-lints)",
        ]
    );
    let lints = super::LINTS
        .replace(
            "libraries = []",
            "libraries = [{ git = \"https://github.com/sourceorigin-dev/standard/\", rev = \
             \"7ac0490225a0a4a489c87bd04ad1dcf9273102b5\", pattern = \"lints\" }]",
        )
        .replace("dylint_lib, values", "dylint_lib,values");
    fixture
        .write(
            "Cargo.toml",
            &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n{lints}"),
        )
        .write(
            "just/rust.just",
            "lint:\n    DYLINT_RUSTFLAGS='-D warnings' cargo dylint --all -- --locked\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  rust:\n    steps:\n      - uses: taiki-e/install-action@v2\n        \
             with:\n          tool: just,cargo-dylint@6.3.2,dylint-link@6.3.2\n      \
             - run: just rust lint\n",
        );
    assert_eq!(fixture.violations(Rule::DylintLints), Vec::<String>::new());
}

#[test]
fn the_dylint_cfg_is_added_to_an_existing_check_cfg_list() {
    let fixture = Fixture::new();
    let lints = super::LINTS.replace(
        "\"cfg(dylint_lib, values(any()))\"",
        "'cfg(target_arch, values(\"spirv\"))'",
    );
    let manifest =
        |lints: &str| format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n{lints}");
    fixture
        .add_crate("core", INHERITS)
        .write("Cargo.toml", &manifest(&lints));
    let finding = |violations: Vec<String>| {
        violations
            .into_iter()
            .filter(|violation| violation.contains("`unexpected_cfgs`"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        finding(fixture.violations(Rule::DylintLints)),
        [
            "Cargo.toml:11: `unexpected_cfgs` doesn't declare the cfg the Dylint lints' exceptions \
             use: add `\"cfg(dylint_lib, values(any()))\"` to its `check-cfg` list (dylint-lints)"
        ]
    );
    fixture.fix_rule(Rule::DylintLints);
    assert_eq!(
        fixture.read("Cargo.toml"),
        manifest(&lints.replace("'] }", "', \"cfg(dylint_lib, values(any()))\"] }"))
    );
    assert_eq!(
        finding(fixture.violations(Rule::DylintLints)),
        Vec::<String>::new()
    );
}

#[test]
fn a_check_cfg_list_is_added_to_a_table_without_one() {
    let fixture = Fixture::new();
    let loaded = super::LINTS
        .replace(
            "libraries = []",
            "libraries = [{ git = \"https://github.com/sourceorigin-dev/standard.git\", tag = \
             \"v0.2.0\", pattern = \"lints\" }]",
        )
        .replace(
            "level = \"warn\", check-cfg",
            "level = \"allow\", check-cfg",
        );
    let lints = loaded.replace(", check-cfg = [\"cfg(dylint_lib, values(any()))\"]", "");
    let manifest =
        |lints: &str| format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n{lints}");
    fixture
        .add_crate("core", INHERITS)
        .write("Cargo.toml", &manifest(&lints))
        .write("justfile", "lint:\n    cargo dylint --all\n")
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  rust:\n    steps:\n      - run: cargo install cargo-dylint@6.3.2\n",
        );
    assert_eq!(
        fixture.violations(Rule::DylintLints),
        [
            "Cargo.toml:11: `unexpected_cfgs` doesn't declare the cfg the Dylint lints' exceptions \
             use: add `check-cfg = [\"cfg(dylint_lib, values(any()))\"]` to it (dylint-lints)"
        ]
    );
    fixture.fix_rule(Rule::DylintLints);
    assert_eq!(fixture.read("Cargo.toml"), manifest(&loaded));
    assert_eq!(fixture.violations(Rule::DylintLints), Vec::<String>::new());
}

#[test]
fn ci_installs_the_dylint_version_and_nightly_the_lints_build_with() {
    let fixture = Fixture::new();
    let lints = super::LINTS.replace(
        "libraries = []",
        "libraries = [{ git = \"https://github.com/sourceorigin-dev/standard\", tag = \"v0.2.0\", \
         pattern = \"lints\" }]",
    );
    fixture
        .add_crate("core", INHERITS)
        .write(
            "Cargo.toml",
            &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n{lints}"),
        )
        .write("justfile", "lint:\n    cargo dylint --all\n")
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  rust:\n    steps:\n      - uses: taiki-e/install-action@v2\n        \
             with:\n          tool: just,cargo-dylint@6.3.1,dylint-link\n      \
             - run: |\n          rustup toolchain install nightly-2026-01-01 --profile minimal\n          \
             just lint\n  fuzz:\n    steps:\n      - run: rustup toolchain install nightly-2025-01-01\n",
        );
    assert_eq!(
        fixture.violations(Rule::DylintLints),
        [
            ".github/workflows/ci.yml:6: `cargo-dylint` is installed at `6.3.1`, not at the 6.3.2 \
             the standard's lints build against: install `cargo-dylint@6.3.2` (dylint-lints)",
            ".github/workflows/ci.yml:6: `dylint-link` is installed at no version, not at the \
             6.3.2 the standard's lints build against: install `dylint-link@6.3.2` \
             (dylint-lints)",
            ".github/workflows/ci.yml:8: `nightly-2026-01-01` isn't the nightly-2026-08-20 the \
             standard's lints build on: install `nightly-2026-08-20` (dylint-lints)",
        ]
    );
}

#[test]
fn the_pins_are_the_lints_own() {
    let lints = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lints");
    let read = |file: &str| {
        crate::File(&lints.join(file))
            .required_text()
            .expect("lints/ is read")
    };
    assert!(
        read("Cargo.toml")
            .lines()
            .any(|line| line == format!("dylint_linting = \"={DYLINT}\"")),
        "DYLINT is lints/Cargo.toml's dylint_linting pin"
    );
    assert!(
        read("rust-toolchain.toml")
            .lines()
            .any(|line| line == format!("channel = \"{NIGHTLY}\"")),
        "NIGHTLY is lints/rust-toolchain.toml's channel"
    );
}
