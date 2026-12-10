use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn every_unsafe_fn_but_a_trait_impls_has_a_safety_heading() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            ".gitattributes",
            "crates/core/src/generated.rs linguist-generated\n",
        )
        .write("crates/core/src/generated.rs", "unsafe fn generated() {}\n")
        .write(
            "crates/core/src/lib.rs",
            "/// # Safety\n///\n/// The caller holds the lock.\nunsafe fn documented() {}\n\
         /// ## Safety\nunsafe fn subheading() {}\n\
         /** Reads.\n\n# Safety\n\nThe pointer is valid. */\nunsafe fn block() {}\n\
         /// Writes.\nunsafe fn bare() {}\n\
         /// #Safety\nunsafe fn unspaced() {}\n\
         /// ```\n/// # Safety\n/// ```\nunsafe fn fenced() {}\n\
         fn safe() {\n    unsafe fn nested() {}\n}\n\
         mod inner {\n    impl Buffer {\n        unsafe fn method() {}\n    }\n}\n\
         trait Device {\n    unsafe fn create(&self);\n}\n\
         impl Device for Gpu {\n    unsafe fn create(&self) {\n        \
         unsafe fn helper() {}\n    }\n}\n\
         unsafe extern \"C\" {\n    unsafe fn foreign();\n    safe fn checked();\n}\n",
        );
    let flagged = |line: usize, name: &str| {
        format!(
            "crates/core/src/lib.rs:{line}: `{name}` is an `unsafe fn` without a `# Safety` \
             section: say in its docs what a caller must uphold (safety-section)"
        )
    };
    assert_eq!(
        fixture.violations(Rule::SafetySection),
        [
            flagged(14, "bare"),
            flagged(16, "unspaced"),
            flagged(20, "fenced"),
            flagged(22, "nested"),
            flagged(26, "method"),
            flagged(30, "create"),
            flagged(34, "helper"),
            flagged(38, "foreign"),
        ]
    );
}
