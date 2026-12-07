//! The engineering standard's rules that need types, as one Dylint library:
//! each module is a lint, and [`register_lints`] registers them all.
#![feature(rustc_private)]

dylint_linting::dylint_library!();

extern crate rustc_ast;
extern crate rustc_hir;
extern crate rustc_lint;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;

mod boxed_dyn_error_in_api;
mod code;
mod error;
mod error_logged_with_debug;
mod error_source_not_marked;
mod free_fn_with_owner;
mod map_err_ignore;
mod report;
mod string_literal_logic;
mod too_many_lines;
mod wildcard_enum_local;

/// Registers each lint with its pass: `lint => pass`.
macro_rules! register {
    ($store:ident: $($lint:path => $pass:expr,)+) => {
        $store.register_lints(&[$($lint),+]);
        $($store.register_late_lint_pass(Box::new(|_| Box::new($pass)));)+
    };
}

/// Registers every lint. Dylint loads the library and calls it by name.
#[expect(
    unsafe_code,
    reason = "Dylint finds the function by its unmangled name"
)]
#[expect(
    clippy::no_mangle_with_rust_abi,
    reason = "Dylint calls it with the Rust ABI of the compiler it loads into"
)]
#[unsafe(no_mangle)]
pub fn register_lints(sess: &rustc_session::Session, store: &mut rustc_lint::LintStore) {
    dylint_linting::init_config(sess);
    register!(store:
        wildcard_enum_local::WILDCARD_ENUM_LOCAL => wildcard_enum_local::WildcardEnumLocal,
        string_literal_logic::STRING_LITERAL_LOGIC => string_literal_logic::StringLiteralLogic,
        error_source_not_marked::ERROR_SOURCE_NOT_MARKED => error_source_not_marked::ErrorSourceNotMarked,
        error_logged_with_debug::ERROR_LOGGED_WITH_DEBUG => error_logged_with_debug::ErrorLoggedWithDebug::configured(),
        free_fn_with_owner::FREE_FN_WITH_OWNER => free_fn_with_owner::FreeFnWithOwner,
        boxed_dyn_error_in_api::BOXED_DYN_ERROR_IN_API => boxed_dyn_error_in_api::BoxedDynErrorInApi,
        too_many_lines::TOO_MANY_LINES => too_many_lines::TooManyLines,
        map_err_ignore::MAP_ERR_IGNORE => map_err_ignore::MapErrIgnore,
    );
}
