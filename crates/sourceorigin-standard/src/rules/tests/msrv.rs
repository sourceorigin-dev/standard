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
fn a_promised_rust_is_inherited_by_published_crates_and_checked_in_ci_even_by_a_matrix_leg() {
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
    let does = "which checks the published crates with the Rust 1.88 `Cargo.toml` promises";
    assert_eq!(
        fixture.violations(Rule::Msrv),
        [
            format!(
                ".github/workflows/ci.yml:1: no step runs `just msrv`, or another recipe running \
                 `cargo xtask standard msrv`, {does}: run it in a job (msrv)"
            ),
            "crates/older/Cargo.toml:5: the crate can be published, but doesn't promise the \
             workspace's Rust 1.88: inherit it with `rust-version.workspace = true`, or set \
             `publish = false` (msrv)"
                .to_owned(),
            "crates/published/Cargo.toml:1: the crate can be published, but doesn't promise the \
             workspace's Rust 1.88: inherit it with `rust-version.workspace = true`, or set \
             `publish = false` (msrv)"
                .to_owned(),
            format!(
                "justfile:1: `just msrv` doesn't run `cargo xtask standard msrv`, {does}: run it \
                 in the `msrv` recipe, or in a recipe it runs (msrv)"
            ),
        ]
    );

    fixture
        .write(
            "justfile",
            "msrv: check\ncheck:\n    @cargo xtask standard msrv --all-features\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  rust:\n    strategy:\n      matrix:\n        include:\n          - run: \
             |\n              nix develop --command just check\n    steps:\n      - run: \
             ${{ matrix.run }}\n",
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
