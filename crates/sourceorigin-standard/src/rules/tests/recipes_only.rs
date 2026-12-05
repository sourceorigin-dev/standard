use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn t3_and_ci_run_recipes() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            "t3.json",
            "{\n  \"scripts\": [\n    { \"name\": \"Lint\", \"command\": \"just lint\" },\n    \
             { \"name\": \"Check\", \"command\": \"cargo check --locked\" }\n  ]\n}\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  rust:\n    steps:\n      - run: just lint\n      - run: |\n          \
             cargo build --locked --package xtask\n          cargo +1.85 check --locked\n",
        )
        .write(
            ".github/actions/ui/action.yml",
            "runs:\n  using: composite\n  steps:\n    - run: cargo build --locked\n      shell: bash\n",
        )
        .write(
            "standard.toml",
            "cargo-in-ci = [\n  \"cargo +1.85 check --locked\",\n  \"cargo xtask dist\",\n]\n",
        );
    assert_eq!(
        fixture.violations(Rule::RecipesOnly),
        [
            ".github/actions/ui/action.yml:4: `cargo build --locked` runs Cargo rather than a \
             recipe: run a recipe of the justfile, or list the line in standard.toml's \
             `cargo-in-ci` if no recipe fits (recipes-only)",
            ".github/workflows/ci.yml:7: `cargo build --locked --package xtask` runs Cargo \
             rather than a recipe: run a recipe of the justfile, or list the line in \
             standard.toml's `cargo-in-ci` if no recipe fits (recipes-only)",
            "standard.toml:3: `cargo-in-ci` lists `cargo xtask dist`, which no workflow runs: \
             remove it (recipes-only)",
            "t3.json:4: `cargo check --locked` isn't a recipe: add it to the justfile, and run \
             it with `just` (recipes-only)",
        ]
    );
}

#[test]
fn the_command_word_counts_not_the_first_word() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            "t3.json",
            "{\n  \"scripts\": [\n    { \"name\": \"Lint\", \"command\": \"FOO=1 just lint\" }\n  ]\n}\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  rust:\n    steps:\n      - run: just lint\n      \
             - run: FOO=1 cargo test\n      - run: if cargo build; then echo ok; fi\n      \
             - run: \"! cargo check\"\n      - run: env RUSTFLAGS=-Dwarnings cargo clippy\n      \
             - run: FOO=1 cargo xtask dist\n      - run: |\n          # build; cargo test\n",
        )
        .write("standard.toml", "cargo-in-ci = [\"FOO=1 cargo xtask dist\"]\n");
    let runs_cargo = |line: usize, command: &str| {
        format!(
            ".github/workflows/ci.yml:{line}: `{command}` runs Cargo rather than a recipe: run \
             a recipe of the justfile, or list the line in standard.toml's `cargo-in-ci` if \
             no recipe fits (recipes-only)"
        )
    };
    assert_eq!(
        fixture.violations(Rule::RecipesOnly),
        [
            runs_cargo(6, "FOO=1 cargo test"),
            runs_cargo(7, "if cargo build; then echo ok; fi"),
            runs_cargo(8, "! cargo check"),
            runs_cargo(9, "env RUSTFLAGS=-Dwarnings cargo clippy"),
        ]
    );
}
