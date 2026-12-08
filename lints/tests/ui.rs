//! The UI tests: each lint's `ui/<lint>.rs` example produces the
//! diagnostics in its `.stderr`, with the library's other lints allowed and
//! the `dylint.toml` the lint needs. A case that needs other flags or
//! another `dylint.toml` has its own example, `ui/<lint>_<case>.rs`.

use dylint_testing::ui::Test;

/// Every lint of the library, which each test allows but its own.
const LINTS: &[&str] = &[
    "wildcard_enum_local",
    "error_source_not_marked",
    "error_logged_with_debug",
    "free_fn_with_owner",
    "boxed_dyn_error_in_api",
    "map_err_ignore",
];

/// The test of `lint` on the example `example`.
fn ui(lint: &str, example: &str) -> Test {
    let mut test = Test::example(env!("CARGO_PKG_NAME"), example);
    test.rustc_flags(
        LINTS
            .iter()
            .filter(|&&other| other != lint)
            .flat_map(|other| ["-A", other]),
    );
    test
}

/// One test per lint, on the example named after it.
macro_rules! lints {
    ($($lint:ident),+ $(,)?) => {
        $(
            #[test]
            fn $lint() {
                ui(stringify!($lint), stringify!($lint)).run();
            }
        )+
    };
}

lints!(
    error_source_not_marked,
    error_logged_with_debug,
    free_fn_with_owner,
    boxed_dyn_error_in_api,
    map_err_ignore,
);

#[test]
fn error_logged_with_debug_configured() {
    ui(
        "error_logged_with_debug",
        "error_logged_with_debug_configured",
    )
    .dylint_toml("[error_logged_with_debug]\nchain_helper = \"ErrorChain\"")
    .run();
}

#[test]
fn wildcard_enum_local() {
    ui("wildcard_enum_local", "wildcard_enum_local")
        .dylint_toml(
            "[wildcard_enum_local]\nenums = [\"wildcard_enum_local::Kind\", \
             \"wildcard_enum_local::events::Event\", \"wildcard_enum_local::Columns\", \
             \"wildcard_enum_local::Missing\", \"other_crate::Missing\", \"std::io::ErrorKind\"]",
        )
        .run();
}

#[test]
fn wildcard_enum_local_tests() {
    ui("wildcard_enum_local", "wildcard_enum_local_tests")
        .dylint_toml("[wildcard_enum_local]\nenums = [\"wildcard_enum_local_tests::Event\"]")
        .rustc_flags(["--test"])
        .run();
}
