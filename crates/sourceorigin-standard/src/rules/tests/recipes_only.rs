use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// The violation of `ci.yml`'s line `line`, which runs Cargo in `command`.
fn runs_cargo(line: usize, command: &str) -> String {
    format!(
        ".github/workflows/ci.yml:{line}: `{command}` runs Cargo rather than a recipe: run a \
         recipe of the justfile, or list the line in standard.toml's `cargo-in-ci` if no recipe \
         fits (recipes-only)"
    )
}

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

#[test]
fn comments_and_heredocs_are_text_and_substitutions_and_wrappers_run() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  rust:\n    steps:\n      - run: |\n          just lint # then; cargo \
         test\n          cat <<EOF > notes.md\n          cargo test\n          EOF\n      \
         - run: version=$(cargo metadata --format-version 1)\n      \
         - run: timeout 10m cargo test\n      - run: sudo -u ci cargo test\n      \
         - run: JOBS=${JOBS:-$(nproc)} cargo test\n      - run: FOO=$(date)x cargo test\n      \
         - run: |\n          RUSTFLAGS=\"-D warnings\" \\\n            cargo test\n",
    );
    assert_eq!(
        fixture.violations(Rule::RecipesOnly),
        [
            runs_cargo(10, "version=$(cargo metadata --format-version 1)"),
            runs_cargo(11, "timeout 10m cargo test"),
            runs_cargo(12, "sudo -u ci cargo test"),
            runs_cargo(13, "JOBS=${JOBS:-$(nproc)} cargo test"),
            runs_cargo(14, "FOO=$(date)x cargo test"),
            runs_cargo(17, "cargo test"),
        ]
    );
}
