use super::{Fixture, INHERITS, LINTS};
use crate::rules::Rule;

/// The end of a manifest whose crate has a version, which a crate needs to
/// be published.
const VERSIONED: &str = "version = \"0.1.0\"\n";

/// A root manifest promising Rust 1.88.
fn promising() -> String {
    format!(
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[workspace.package]\n\
         edition = \"2024\"\nrust-version = \"1.88\"\n\n{LINTS}"
    )
}

#[test]
fn a_promised_rust_is_inherited_by_published_crates_and_checked_in_ci() {
    let fixture = Fixture::new();
    fixture.add_crate("published", &format!("{VERSIONED}{INHERITS}"));
    assert_eq!(fixture.violations(Rule::Msrv), Vec::<String>::new());

    fixture
        .write("Cargo.toml", &promising())
        .add_crate(
            "inherits",
            &format!("{VERSIONED}rust-version.workspace = true\n{INHERITS}"),
        )
        .add_crate(
            "private",
            &format!("{VERSIONED}publish = false\n{INHERITS}"),
        )
        .add_crate(
            "older",
            &format!("{VERSIONED}rust-version = \"1.86\"\n{INHERITS}"),
        )
        .write("justfile", "msrv:\n    cargo check --locked\n")
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  msrv:\n    steps:\n      - run: just msrv-check\n",
        );
    assert_eq!(
        fixture.violations(Rule::Msrv),
        [
            ".github/workflows/ci.yml:1: no step runs `just msrv`, so CI doesn't check the Rust \
             1.88 `Cargo.toml` promises: run it in a job (msrv)",
            "crates/older/Cargo.toml:5: the crate can be published, but doesn't promise the \
             workspace's Rust 1.88: inherit it with `rust-version.workspace = true`, or set \
             `publish = false` (msrv)",
            "crates/published/Cargo.toml:1: the crate can be published, but doesn't promise the \
             workspace's Rust 1.88: inherit it with `rust-version.workspace = true`, or set \
             `publish = false` (msrv)",
            "justfile:1: `Cargo.toml` promises Rust 1.88, but no `msrv` recipe checks it: add \
             one running `cargo xtask standard msrv`, with any options `cargo check` takes, such \
             as `--all-features` (msrv)",
        ]
    );

    fixture
        .write(
            "justfile",
            "msrv:\n    @cargo xtask standard msrv --all-features\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  msrv:\n    steps:\n      - run: |\n          just msrv\n",
        )
        .fix_rule(Rule::Msrv);
    assert_eq!(
        fixture.violations(Rule::Msrv),
        [
            "crates/older/Cargo.toml:5: the crate can be published, but doesn't promise the \
             workspace's Rust 1.88: inherit it with `rust-version.workspace = true`, or set \
             `publish = false` (msrv)",
        ]
    );
}
