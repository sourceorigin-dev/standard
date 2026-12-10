use super::{Fixture, INHERITS};
use crate::rules::Rule;

/// A file of every kind of comment, and comment markers inside literals.
const COMMENTS: &str = r##"//! Module docs.

// A plain comment,
// continued.
fn a() {
    let text = "// in a string"; /* a block */
    // SAFETY: a marked comment.
    let raw = r#"/* in a raw string */"#; // TODO: not part of the SAFETY: comment.
    let slash = '/';
    // INVARIANT: a fact the code relies on.
    /* nested /* inner */ still in it */
}
//// Four slashes.
/// Item docs.
fn b() {}
// wall-clock: the server only says it is up by answering.
#[test]
fn c() {}
// EXTERNAL: GitHub returns at most 100 items a page,
// https://docs.github.com/en/rest/using-the-rest-api/using-pagination-in-the-rest-api.
fn d() {}
"##;

#[test]
fn only_doc_comments_and_marked_comments_pass() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("crates/core/src/lib.rs", COMMENTS)
        .write(
            ".gitattributes",
            "crates/core/src/generated.rs linguist-generated\n",
        )
        .write("crates/core/src/generated.rs", "// Generated: skipped.\n");
    let plain = |line: usize| {
        format!(
            "crates/core/src/lib.rs:{line}: a plain comment: move it into the item's `///` \
             docs, or remove it; only SAFETY:, INVARIANT:, wall-clock: and EXTERNAL: comments \
             stay (rust-comments)"
        )
    };
    assert_eq!(
        fixture.violations(Rule::RustComments),
        [plain(3), plain(6), plain(8), plain(11), plain(13)]
    );
}

#[test]
fn an_external_comment_needs_a_link() {
    let fixture = Fixture::new();
    fixture.add_crate("core", INHERITS).write(
        "crates/core/src/lib.rs",
        "// EXTERNAL: the vendor rounds timeouts up to a second.\n\
         // SAFETY: a link here, https://example.com, is not the external one's.\n\
         fn f() {}\n",
    );
    assert_eq!(
        fixture.violations(Rule::RustComments),
        [
            "crates/core/src/lib.rs:1: an EXTERNAL: comment without a link: link the issue, RFC \
             or vendor document that shows the constraint comes from outside the code, or \
             reshape the code so it needs no comment (rust-comments)"
        ]
    );
}

/// mdBook anchors, a plain line after one, and a name with a space.
const ANCHORED: &str = "\
// ANCHOR: router
fn router() {}
// ANCHOR_END: router
// ANCHOR: handlers
fn handlers() {}
// ANCHOR_END: handlers

// ANCHOR: home
// The home page.
fn home() {}
// ANCHOR_END:home
// ANCHOR: and why
";

#[test]
fn mdbook_anchors_pass_only_with_a_book() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("crates/core/src/lib.rs", ANCHORED);
    let plain = |line: usize, anchors: &str| {
        format!(
            "crates/core/src/lib.rs:{line}: a plain comment: move it into the item's `///` \
             docs, or remove it; only SAFETY:, INVARIANT:, wall-clock: and EXTERNAL: comments \
             stay{anchors} (rust-comments)"
        )
    };
    assert_eq!(
        fixture.violations(Rule::RustComments),
        [
            plain(1, ""),
            plain(3, ""),
            plain(6, ""),
            plain(8, ""),
            plain(11, "")
        ]
    );
    fixture.write("book.toml", "[book]\ntitle = \"Docs\"\n");
    let anchors = ", and mdBook's `ANCHOR: <name>` and `ANCHOR_END: <name>` lines";
    assert_eq!(
        fixture.violations(Rule::RustComments),
        [plain(8, anchors), plain(11, anchors)]
    );
}

#[test]
fn docs_span_at_most_the_configured_lines() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write("standard.toml", "[comments]\ndoc-lines = 3\n")
        .write(
            "crates/core/src/lib.rs",
            "//! The crate's docs.\n//! Two.\n//! Three.\n//! Four.\n\nmod long;\n\n\
             /// One.\n/// Two.\n#[derive(Debug)]\n/// Three.\n/// Four.\npub struct Long;\n\
             /** One.\nTwo. */\npub fn block() {}\n\
             /// One.\n/// ```\n/// let code = 1;\n/// let more = 2;\n/// ```\n/// Two.\n\
             pub fn example() {}\n",
        )
        .write(
            "crates/core/src/long.rs",
            "//! One.\n//! Two.\n//! Three.\n//! Four.\n",
        );
    let long = |path: &str, line: usize| {
        format!(
            "crates/core/src/{path}:{line}: docs of 4 lines, code blocks aside, over the 3 of \
             standard.toml's `[comments] doc-lines`: keep what a reader of the item needs, and \
             move the rest to the crate's docs (doc-length)"
        )
    };
    assert_eq!(
        fixture.violations(Rule::DocLength),
        [long("lib.rs", 8), long("long.rs", 1)]
    );
}
