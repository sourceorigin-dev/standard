//! `expect_used`: an `expect` that panics where the code could handle the
//! error, but on a write into a `String`, which can't fail.

use clippy_utils::is_from_proc_macro;
use rustc_hir::attrs::lang_items::LangItem;
use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty;
use rustc_span::{Symbol, sym};

use crate::code::Code;
use crate::report::Report;

dylint_linting::declare_lint! {
    /// Flags `.expect()` on an `Option` or `Result`, and `.expect_err()` on
    /// a `Result`, as Clippy's `expect_used` does: it panics where the code
    /// could handle the error. Propagate it with `?`, or handle it.
    ///
    /// Not flagged: an `expect` on a write into a `String` (`write!`,
    /// `writeln!`, or another `fmt::Write` method), which can't fail; code
    /// in a `const` context, where a panic fails the build; test code; and
    /// code a macro writes, as Clippy spares it.
    pub EXPECT_USED,
    Warn,
    "an `expect` that panics where the code could handle the error"
}

dylint_linting::declare_lint_pass!(ExpectUsed => [EXPECT_USED]);

impl<'tcx> LateLintPass<'tcx> for ExpectUsed {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if let ExprKind::MethodCall(method, value, _, _) = expr.kind
            && let Some(kind) = Self::fallible(cx, value)
            && let Some(panics_on) = match (method.ident.name.as_str(), kind) {
                ("expect", Fallible::Option) => Some("`None`"),
                ("expect", Fallible::Result) => Some("an `Err`"),
                ("expect_err", Fallible::Result) => Some("an `Ok`"),
                _ => None,
            }
            && !Self::writes_to_string(cx, value)
            && !expr.span.from_expansion()
            && !is_from_proc_macro(cx, expr)
            && !clippy_utils::is_inside_always_const_context(cx.tcx, expr.hir_id)
            && !cx.in_tests(expr.hir_id)
        {
            Report::new(
                EXPECT_USED,
                format!("this `{}` panics on {panics_on}", method.ident),
                "propagate the error with `?`, or handle it; an `expect` on a write into a \
                 `String`, which can't fail, passes",
            )
            .emit(cx, expr.hir_id, expr.span);
        }
    }
}

/// The types whose `expect` panics.
#[derive(Clone, Copy)]
enum Fallible {
    Option,
    Result,
}

impl ExpectUsed {
    /// Which of `Option` and `Result` `value` is, if either.
    fn fallible(cx: &LateContext<'_>, value: &Expr<'_>) -> Option<Fallible> {
        let ty::Adt(adt, _) = cx.typeck_results().expr_ty(value).kind() else {
            return None;
        };
        if cx.tcx.is_diagnostic_item(sym::Option, adt.did()) {
            Some(Fallible::Option)
        } else if cx.tcx.is_diagnostic_item(sym::Result, adt.did()) {
            Some(Fallible::Result)
        } else {
            None
        }
    }

    /// Whether `value` calls a method of `fmt::Write` on a `String`, such as
    /// the `write_fmt` a `write!` or `writeln!` calls, which `String`
    /// implements without failing.
    fn writes_to_string(cx: &LateContext<'_>, value: &Expr<'_>) -> bool {
        let ExprKind::MethodCall(_, destination, _, _) = value.kind else {
            return false;
        };
        cx.typeck_results()
            .type_dependent_def_id(value.hir_id)
            .and_then(|method| cx.tcx.trait_of_assoc(method))
            .is_some_and(|write| Self::is_fmt_write(cx, write))
            && cx
                .typeck_results()
                .expr_ty(destination)
                .peel_refs()
                .ty_adt_def()
                .is_some_and(|adt| cx.tcx.is_lang_item(adt.did(), LangItem::String))
    }

    /// Whether `def_id` is `core::fmt::Write`.
    fn is_fmt_write(cx: &LateContext<'_>, def_id: DefId) -> bool {
        cx.tcx.crate_name(def_id.krate) == sym::core
            && cx.tcx.item_name(def_id) == Symbol::intern("Write")
            && cx
                .tcx
                .opt_parent(def_id)
                .is_some_and(|module| cx.tcx.item_name(module) == sym::fmt)
    }
}
