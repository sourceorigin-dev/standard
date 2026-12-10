use super::{Fixture, INHERITS};
use crate::rules::Rule;

#[test]
fn each_crates_error_is_public_in_the_errors_module_beside_its_result() {
    let fixture = Fixture::new();
    fixture
        .add_crate("core", INHERITS)
        .write(
            "crates/core/src/lib.rs",
            "mod errors;\nmod version;\n#[cfg(test)]\nmod tests {\n    \
             #[derive(thiserror::Error)]\n    enum Error {}\n}\n",
        )
        .write(
            "crates/core/src/errors.rs",
            "#[derive(Debug, thiserror::Error)]\npub enum Error {}\n\
             pub type Result<T, E = Error> = std::result::Result<T, E>;\n",
        )
        .write(
            "crates/core/src/version.rs",
            "#[derive(Debug, Error)]\npub enum ParseVersionError {}\n",
        )
        .write(
            "crates/core/src/bin/tool.rs",
            "#[derive(Debug, thiserror::Error)]\nenum Error {}\nfn main() {}\n",
        )
        .write(
            "crates/core/tests/it.rs",
            "#[derive(Debug, Error)]\nenum Error {}\n",
        )
        .add_crate("nested", INHERITS)
        .write("crates/nested/src/lib.rs", "mod errors;\n")
        .write(
            "crates/nested/src/errors/mod.rs",
            "mod native;\n#[derive(Error)]\npub enum Error {}\n\
             pub type Result<T> = std::result::Result<T, crate::errors::Error>;\n",
        )
        .write("crates/nested/src/errors/native.rs", "")
        .add_crate("rhi", INHERITS)
        .write("crates/rhi/src/lib.rs", "mod error;\n")
        .write(
            "crates/rhi/src/error.rs",
            "#[derive(Debug, thiserror::Error)]\npub enum Error {}\n",
        )
        .add_crate("app", INHERITS)
        .write("crates/app/src/lib.rs", "mod errors;\n")
        .write(
            "crates/app/src/errors.rs",
            "#[derive(Debug, thiserror::Error)]\nenum Error {}\n\
             pub type Result<T> = std::result::Result<T, std::io::Error>;\n",
        );
    assert_eq!(fixture.violations(Rule::ErrorsModule), Vec::<String>::new());
    fixture.write("standard.toml", "errors-module = true\n");
    assert_eq!(
        fixture.violations(Rule::ErrorsModule),
        [
            "crates/app/src/errors.rs:2: the crate's `Error` is part of its API: make it `pub` \
             (errors-module)",
            "crates/app/src/errors.rs:2: declare the crate's `Result` beside `Error`: `pub type \
             Result<T, E = Error> = std::result::Result<T, E>;` (errors-module)",
            "crates/rhi/src/error.rs:2: a crate's `Error` lives in `crates/rhi/src/errors.rs`: \
             move it there, beside `pub type Result<T, E = Error> = std::result::Result<T, E>;` \
             (errors-module)",
        ]
    );
}
