use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn lint_runs_clippy_on_each_crate_alone() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            "justfile",
            "lint:\n    #!/usr/bin/env bash\n    for manifest in crates/*/Cargo.toml; do\n        \
             cargo clippy --locked --manifest-path \"$manifest\" -- -D warnings\n    done\n\
             other:\n    cargo xtask standard lint-crates\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  lint:\n    steps:\n      - run: just lint\n",
        );
    let does = "which lints each crate alone";
    assert_eq!(
        fixture.violations(Rule::LintCrates),
        [
            format!(
                ".github/workflows/ci.yml:1: no step runs `just lint`, or another recipe running \
                 `cargo xtask standard lint-crates`, {does}: run it in a job (lint-crates)"
            ),
            format!(
                "justfile:1: `just lint` doesn't run `cargo xtask standard lint-crates`, {does}: \
                 run it in the `lint` recipe, or in a recipe it runs (lint-crates)"
            ),
        ]
    );

    fixture.write(
        "justfile",
        "lint: clippy\n    just alone\nclippy:\n    cargo clippy --locked --workspace\n\
         alone:\n    @cargo xtask standard lint-crates\n",
    );
    assert_eq!(fixture.violations(Rule::LintCrates), Vec::<String>::new());

    fixture
        .write(
            "justfile",
            "mod rust 'just/rust.just'\nmod web 'just/web.just'\nlint: rust::lint web::lint\n",
        )
        .write("just/web.just", "lint:\n    pnpm lint\n")
        .write(
            "just/rust.just",
            "lint: clippy\nclippy:\n    just rust alone\nalone:\n    \
             cargo xtask standard lint-crates\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  lint:\n    steps:\n      - run: just rust lint\n      - run: just web lint\n",
        );
    assert_eq!(fixture.violations(Rule::LintCrates), Vec::<String>::new());
}
