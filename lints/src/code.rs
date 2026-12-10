//! What the lints ask of the code they read: where it sits, and what its
//! definitions declare.

use clippy_utils::is_in_test;
use rustc_hir::HirId;
use rustc_hir::def_id::DefId;
use rustc_lint::{LateContext, LintContext};
use rustc_middle::query::IntoQueryKey;
use rustc_middle::ty::{FnSig, Ty};

/// What a lint asks of the code around a node, and of a definition.
pub(crate) trait Code<'tcx> {
    /// Whether `hir_id` is test code: inside a `#[test]` function or a
    /// `#[cfg(test)]` item, or in an integration test (a test crate whose root
    /// is in its package's `tests` folder, such as `tests/<name>.rs` or
    /// `tests/<name>/main.rs`). A library's or binary's own test build is
    /// not, so its other code reads as in its normal build, even in a package
    /// whose own folder is named `tests`.
    fn in_tests(&self, hir_id: HirId) -> bool;

    /// Whether the crate is a benchmark: its root is in its package's
    /// `benches` folder, such as `benches/<name>.rs` or
    /// `benches/<name>/main.rs`.
    fn in_benches(&self) -> bool;

    /// Whether the crate's root is in its package's `directory` folder, as
    /// for `<directory>/<name>.rs` or `<directory>/<name>/main.rs`.
    fn root_in(&self, directory: &str) -> bool;

    /// Whether code inside the workspace's root defines `def_id`: this
    /// crate, or another whose sources Cargo passes to the compiler by a path
    /// relative to that root, as it does a member's or a path dependency's
    /// inside it, where a registry dependency's and the standard library's
    /// are absolute.
    fn in_workspace(&self, def_id: DefId) -> bool;

    /// The type of the item, field or impl `def_id`, over its own generic
    /// parameters.
    fn declared_type(&self, def_id: impl IntoQueryKey<DefId>) -> Ty<'tcx>;

    /// The signature of the function `def_id`, over its own generic
    /// parameters, with its outer binder stripped: its late-bound lifetimes
    /// are escaping bound variables, which the caller must handle.
    fn declared_sig(&self, def_id: impl IntoQueryKey<DefId>) -> FnSig<'tcx>;
}

impl<'tcx> Code<'tcx> for LateContext<'tcx> {
    fn in_tests(&self, hir_id: HirId) -> bool {
        let integration = self.sess().is_test_crate() && self.root_in("tests");
        integration || is_in_test(self.tcx, hir_id)
    }

    fn in_benches(&self) -> bool {
        self.root_in("benches")
    }

    fn root_in(&self, directory: &str) -> bool {
        self.sess()
            .local_crate_source_file()
            .and_then(rustc_span::RealFileName::into_local_path)
            .zip(std::env::var_os("CARGO_MANIFEST_DIR"))
            .is_some_and(|(root, package)| {
                std::path::absolute(root).is_ok_and(|root| {
                    root.strip_prefix(package)
                        .is_ok_and(|root| root.starts_with(directory))
                })
            })
    }

    fn in_workspace(&self, def_id: DefId) -> bool {
        def_id.is_local()
            || self
                .sess()
                .source_map()
                .span_to_filename(self.tcx.def_span(def_id))
                .into_local_path()
                .is_some_and(|path| path.is_relative())
    }

    fn declared_type(&self, def_id: impl IntoQueryKey<DefId>) -> Ty<'tcx> {
        self.tcx
            .type_of(def_id)
            .instantiate_identity()
            .skip_norm_wip()
    }

    fn declared_sig(&self, def_id: impl IntoQueryKey<DefId>) -> FnSig<'tcx> {
        self.tcx
            .fn_sig(def_id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder()
    }
}
