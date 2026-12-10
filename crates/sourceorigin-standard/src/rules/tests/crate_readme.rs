use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn each_library_includes_its_readme_as_its_docs() {
    let fixture = Fixture::new();
    fixture
        .add_crate("documented", INHERITS)
        .write("crates/documented/README.md", "# documented\n")
        .write(
            "crates/documented/src/lib.rs",
            "#![doc = include_str!(\"../README.md\")]\n",
        )
        .add_crate("flat", &format!("{INHERITS}\n[lib]\npath = \"lib.rs\"\n"))
        .remove("crates/flat/src/lib.rs")
        .write("crates/flat/README.md", "# flat\n")
        .write(
            "crates/flat/lib.rs",
            "#![doc = include_str!(\"README.md\")]\n",
        )
        .add_crate("bare", INHERITS)
        .add_crate("prose", INHERITS)
        .write("crates/prose/README.md", "# prose\n")
        .write("crates/prose/src/lib.rs", "//! Prose.\n")
        .add_crate("other", INHERITS)
        .write("crates/other/README.md", "# other\n")
        .write("crates/other/NOTES.md", "# notes\n")
        .write(
            "crates/other/src/lib.rs",
            "#![doc = include_str!(\"../NOTES.md\")]\n",
        )
        .add_crate("tool", INHERITS)
        .remove("crates/tool/src/lib.rs")
        .write("crates/tool/src/main.rs", "fn main() {}\n");
    assert_eq!(fixture.violations(Rule::CrateReadme), Vec::<String>::new());
    fixture.write("standard.toml", "crate-readme = true\n");
    let include = "make README.md the crate's docs: start the file with `#![doc = \
                   include_str!(\"../README.md\")]`, moving any `//!` docs into the README \
                   (crate-readme)";
    assert_eq!(
        fixture.violations(Rule::CrateReadme),
        [
            "crates/bare/Cargo.toml:1: `bare` has no README.md: write one beside its manifest, \
             saying what the crate is and how to use it, and make it the crate's docs with \
             `#![doc = include_str!(\"../README.md\")]` atop `crates/bare/src/lib.rs` (crate-readme)"
                .to_owned(),
            format!("crates/other/src/lib.rs:1: {include}"),
            format!("crates/prose/src/lib.rs:1: {include}"),
        ]
    );
}
