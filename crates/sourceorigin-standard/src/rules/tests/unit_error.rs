use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn no_error_is_unit_outside_test_code() {
    let fixture = Fixture::new();
    fixture
        .add_dylint_library(
            "tools/lints",
            "fn f() -> Result<(), ()> {\n    Ok(())\n}\nfn main() {}\n",
        )
        .add_crate("core", INHERITS)
        .write(
            ".gitattributes",
            "crates/core/src/generated.rs linguist-generated\n",
        )
        .write(
            "crates/core/src/generated.rs",
            "type Parsed = Result<u8, ()>;\n",
        )
        .write(
            "crates/core/src/lib.rs",
            "fn parse(text: &str) -> Result<u8, ()> {\n    Err(())\n}\n\
         type Parsed = std::result::Result<u8, ()>;\n\
         impl FromStr for Mode {\n    type Err = ();\n}\n\
         impl TryFrom<u8> for Mode {\n    type Error = ();\n}\n\
         fn fine() -> io::Result<()> {\n    Ok(())\n}\n\
         #[cfg(test)]\nmod tests {\n    fn helper() -> Result<(), ()> {\n        Ok(())\n    }\n}\n\
         #[cfg(all(test, unix))]\nimpl FromStr for Fixture {\n    type Err = ();\n}\n\
         fn local() {\n    #[cfg(test)]\n    let r: Result<(), ()> = Ok(());\n}\n\
         fn unit() {\n    #[cfg(test)]\n    {\n        let _: Option<Result<(), ()>> = None;\n    }\n}\n",
        );
    let fix = "an error of `()` says nothing of what failed: return an error type that does, or \
               an `Option` when absence is the only failure (unit-error)";
    assert_eq!(
        fixture.violations(Rule::UnitError),
        [
            format!("crates/core/src/lib.rs:1: `Result<_, ()>`: {fix}"),
            format!("crates/core/src/lib.rs:4: `Result<_, ()>`: {fix}"),
            format!("crates/core/src/lib.rs:6: `type Err = ()`: {fix}"),
            format!("crates/core/src/lib.rs:9: `type Error = ()`: {fix}"),
        ]
    );
}
