use super::{Fixture, INHERITS, LINTS};
use crate::rules::Rule;

#[test]
fn a_book_is_checked_by_a_recipe_ci_runs() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("justfile", "lint:\n    cargo clippy --locked\n");
    assert_eq!(fixture.violations(Rule::DocsCheck), Vec::<String>::new());

    fixture
        .write("book.toml", "[book]\nsrc = \"docs\"\n")
        .write("docs/SUMMARY.md", "# Summary\n")
        .write(
            "Cargo.toml",
            &format!(
                "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n\
                 [workspace.package]\nrepository = \"https://gitlab.com/a/b\"\n\n{LINTS}"
            ),
        )
        .write("justfile", "mod docs 'just/docs.just'\n")
        .write(
            "just/docs.just",
            "check:\n    mdbook build\nserve:\n    mdbook serve\n",
        )
        .write(
            ".github/workflows/ci.yml",
            "jobs:\n  docs:\n    steps:\n      - run: just docs serve\n",
        );
    let does = "which builds the book and checks the documentation's links";
    assert_eq!(
        fixture.violations(Rule::DocsCheck),
        [
            format!(
                ".github/workflows/ci.yml:1: no step runs `just docs`, or another recipe running \
                 `cargo xtask standard docs`, {does}: run it in a job (docs-check)"
            ),
            "Cargo.toml:1: `[workspace.package]` names no GitHub `repository`, which `cargo xtask \
             standard docs` keeps links to on `main`: set `repository = \
             \"https://github.com/<owner>/<name>\"` (docs-check)"
                .to_owned(),
            format!(
                "justfile:1: `just docs` doesn't run `cargo xtask standard docs`, {does}: run it \
                 in the `docs` recipe, or in a recipe it runs (docs-check)"
            ),
        ]
    );

    fixture
        .write(
            "Cargo.toml",
            &format!(
                "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n\
                 [workspace.package]\nrepository = \"https://github.com/a/b\"\n\n{LINTS}"
            ),
        )
        .write(
            "just/docs.just",
            "check:\n    @cargo xtask standard docs\nserve:\n    mdbook serve\n",
        );
    assert_eq!(
        fixture.violations(Rule::DocsCheck),
        [format!(
            ".github/workflows/ci.yml:1: no step runs `just docs`, or another recipe running \
             `cargo xtask standard docs`, {does}: run it in a job (docs-check)"
        )]
    );

    fixture.write(
        ".github/workflows/ci.yml",
        "jobs:\n  docs:\n    steps:\n      - run: nix develop .#docs --command just docs\n",
    );
    assert_eq!(fixture.violations(Rule::DocsCheck), Vec::<String>::new());
}
