//! `wildcard_enum_local`: catch-all arms on the enums `dylint.toml` lists.

use std::ops::ControlFlow;

use clippy_utils::diagnostics::span_lint_and_help;
use clippy_utils::paths::{PathNS, lookup_path_str};
use clippy_utils::res::MaybeResPath;
use clippy_utils::visitors::{Descend, for_each_expr};
use clippy_utils::{is_refutable, peel_hir_pat_refs, recurse_or_patterns};
use rustc_hir::def::{CtorKind, DefKind, Res};
use rustc_hir::def_id::{CRATE_DEF_ID, DefId, LOCAL_CRATE};
use rustc_hir::{
    Arm, Expr, ExprKind, HirId, LetStmt, MatchSource, Node, Pat, PatExpr, PatExprKind, PatKind,
};
use rustc_lint::{LateContext, LateLintPass, LintContext};
use rustc_middle::ty::{self, AdtDef, VariantDef};
use rustc_span::ExpnKind;

use crate::code::Code;
use crate::report::Report;

dylint_linting::declare_lint! {
    /// Flags a `_` arm, or a catch-all binding arm (`other`, `other @ _`)
    /// whose body doesn't forward its binding, in a `match` on an enum listed
    /// under `[wildcard_enum_local] enums` in `dylint.toml`
    /// (`"my_crate::events::Event"`). A use inside a macro, a `let _ =` or a
    /// `let _name =` doesn't forward it. Name the remaining variants instead.
    /// Also flags, at the crate's root, an entry whose first segment names
    /// the crate being linted but which names no enum.
    ///
    /// Not flagged: a `#[non_exhaustive]` enum of another crate, guarded
    /// arms, matches a macro expands to, and test code (`#[test]`
    /// functions, `#[cfg(test)]` items and integration tests).
    pub WILDCARD_ENUM_LOCAL,
    Warn,
    "a catch-all arm in a `match` on an enum `dylint.toml` lists"
}

/// The pass, with the enums `dylint.toml` lists.
pub(crate) struct WildcardEnumLocal {
    /// The paths `dylint.toml`'s `enums` lists.
    listed: Vec<String>,
    /// The enums those paths resolve to in the crate being linted, which
    /// [`LateLintPass::check_crate`] fills.
    enums: Vec<DefId>,
}

dylint_linting::impl_lint_pass!(WildcardEnumLocal => [WILDCARD_ENUM_LOCAL]);

/// The lint's table in the linted workspace's `dylint.toml`.
#[derive(Default, serde::Deserialize)]
struct Config {
    /// The paths of the enums whose matches are checked, each
    /// `crate_name::module::Enum`.
    enums: Vec<String>,
}

impl WildcardEnumLocal {
    /// The pass, configured from `[wildcard_enum_local]` in `dylint.toml`.
    pub(crate) fn configured() -> Self {
        let config: Config = dylint_linting::config_or_default("wildcard_enum_local");
        Self {
            listed: config.enums,
            enums: Vec::new(),
        }
    }

    /// Whether the lint checks a `match` on `adt`: `dylint.toml` lists it,
    /// and it isn't another crate's `#[non_exhaustive]` enum.
    fn checks(&self, adt: AdtDef<'_>) -> bool {
        self.enums.contains(&adt.did())
            && (adt.did().is_local() || !adt.is_variant_list_non_exhaustive())
    }
}

impl<'tcx> LateLintPass<'tcx> for WildcardEnumLocal {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        let krate = cx.tcx.crate_name(LOCAL_CRATE);
        for path in &self.listed {
            let enums: Vec<DefId> = lookup_path_str(cx.tcx, PathNS::Type, path)
                .into_iter()
                .filter(|&id| cx.tcx.def_kind(id) == DefKind::Enum)
                .collect();
            if enums.is_empty() && path.split("::").next() == Some(krate.as_str()) {
                span_lint_and_help(
                    cx,
                    WILDCARD_ENUM_LOCAL,
                    cx.sess()
                        .source_map()
                        .span_until_char(cx.tcx.def_span(CRATE_DEF_ID), '\n'),
                    format!(
                        "`{path}`, under `[wildcard_enum_local]` in `dylint.toml`, names no enum \
                         of `{krate}`"
                    ),
                    None,
                    "write the path of an enum this crate defines or re-exports, or remove the \
                     entry",
                );
            }
            self.enums.extend(enums);
        }
    }

    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if let Some(enum_match) = EnumMatch::of(cx, expr)
            && self.checks(enum_match.adt)
            && let Some(catch_all) = enum_match.catch_all()
            && !cx.in_tests(expr.hir_id)
        {
            let remaining = enum_match.remaining();
            if remaining.is_empty() {
                return;
            }
            let path = cx.tcx.def_path_str(enum_match.adt.did());
            let names: Vec<String> = remaining
                .iter()
                .map(|variant| format!("{path}::{}{}", variant.name, EnumMatch::fields(variant)))
                .collect();
            Report::new(
                WILDCARD_ENUM_LOCAL,
                format!("catch-all arm on `{path}`, which `dylint.toml` lists"),
                format!(
                    "match its remaining variants by name: `{}`",
                    names.join(" | ")
                ),
            )
            .emit(cx, catch_all.hir_id, catch_all.pat.span);
        }
    }
}

/// A `match` the source writes on an enum.
struct EnumMatch<'a, 'tcx> {
    /// The lint's context.
    cx: &'a LateContext<'tcx>,
    /// The enum it matches on.
    adt: AdtDef<'tcx>,
    /// Its arms.
    arms: &'tcx [Arm<'tcx>],
}

impl<'a, 'tcx> EnumMatch<'a, 'tcx> {
    /// `expr`, when it is a `match` on an enum or a reference to one that no
    /// macro expands to.
    fn of(cx: &'a LateContext<'tcx>, expr: &'tcx Expr<'tcx>) -> Option<Self> {
        if let ExprKind::Match(scrutinee, arms, MatchSource::Normal) = expr.kind
            && !expr.span.from_expansion()
            && let ty::Adt(adt, _) = cx.typeck_results().expr_ty(scrutinee).peel_refs().kind()
            && adt.is_enum()
        {
            Some(Self {
                cx,
                adt: *adt,
                arms,
            })
        } else {
            None
        }
    }

    /// The first catch-all arm, unless every arm is one, or that arm's body
    /// uses its binding.
    fn catch_all(&self) -> Option<&'tcx Arm<'tcx>> {
        let catch_all = self.arms.iter().find(|arm| Self::is_catch_all(arm))?;
        (self.arms.iter().any(|arm| !Self::is_catch_all(arm))
            && !self.uses_binding(catch_all.body, catch_all.pat))
        .then_some(catch_all)
    }

    /// Whether `pat` binds the value it matches (`other`, `outer @ other @ _`)
    /// and `body` forwards one of those bindings.
    fn uses_binding(&self, body: &'tcx Expr<'tcx>, pat: &'tcx Pat<'tcx>) -> bool {
        match peel_hir_pat_refs(pat).0.kind {
            PatKind::Binding(_, binding, _, inner) => {
                self.forwards(body, binding)
                    || inner.is_some_and(|inner| self.uses_binding(body, inner))
            }
            _ => false,
        }
    }

    /// Whether `body` uses `binding` outside a macro's expansion and a
    /// `let _ =`.
    fn forwards(&self, body: &'tcx Expr<'tcx>, binding: HirId) -> bool {
        for_each_expr(self.cx.tcx, body, |expr| {
            if matches!(expr.span.ctxt().outer_expn_data().kind, ExpnKind::Macro(..)) {
                ControlFlow::Continue(Descend::No)
            } else if expr.res_local_id() == Some(binding) && !self.discarded(expr) {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(Descend::Yes)
            }
        })
        .is_some()
    }

    /// Whether `expr`, or a borrow of it, initialises a `let _ =` or a
    /// `let _name =`.
    fn discarded(&self, expr: &Expr<'_>) -> bool {
        let mut id = expr.hir_id;
        loop {
            match self.cx.tcx.parent_hir_node(id) {
                Node::Expr(Expr {
                    kind: ExprKind::AddrOf(..),
                    hir_id,
                    ..
                }) => id = *hir_id,
                Node::LetStmt(LetStmt { pat, .. }) => {
                    return match pat.kind {
                        PatKind::Wild => true,
                        PatKind::Binding(_, _, name, None) => name.as_str().starts_with('_'),
                        _ => false,
                    };
                }
                _ => return false,
            }
        }
    }

    /// Whether `arm` matches every value, with no guard.
    fn is_catch_all(arm: &Arm<'_>) -> bool {
        arm.guard.is_none() && Self::matches_all(arm.pat)
    }

    /// Whether `pat` matches every value: `_`, or a binding (`other`,
    /// `other @ _`) of one.
    fn matches_all(pat: &Pat<'_>) -> bool {
        match peel_hir_pat_refs(pat).0.kind {
            PatKind::Wild | PatKind::Binding(_, _, _, None) => true,
            PatKind::Binding(_, _, _, Some(inner)) => Self::matches_all(inner),
            _ => false,
        }
    }

    /// The variants no unguarded arm matches in full.
    fn remaining(&self) -> Vec<&'tcx VariantDef> {
        let cx = self.cx;
        let mut remaining: Vec<&VariantDef> = self.adt.variants().iter().collect();
        for arm in self.arms.iter().filter(|arm| arm.guard.is_none()) {
            recurse_or_patterns(arm.pat, |pat| {
                let pat = peel_hir_pat_refs(pat).0;
                let covered = match pat.kind {
                    PatKind::Expr(PatExpr {
                        hir_id,
                        kind: PatExprKind::Path(path),
                        ..
                    }) => match cx.qpath_res(path, *hir_id) {
                        Res::Def(DefKind::Ctor(..), id) => Some(id),
                        _ => None,
                    },
                    PatKind::TupleStruct(path, fields, _)
                        if fields.iter().all(|field| !is_refutable(cx, field)) =>
                    {
                        cx.qpath_res(&path, pat.hir_id).opt_def_id()
                    }
                    PatKind::Struct(path, fields, _)
                        if fields.iter().all(|field| !is_refutable(cx, field.pat)) =>
                    {
                        cx.qpath_res(&path, pat.hir_id).opt_def_id()
                    }
                    _ => None,
                };
                if let Some(id) = covered {
                    remaining.retain(|variant| {
                        variant.ctor_def_id() != Some(id) && variant.def_id != id
                    });
                }
            });
        }
        remaining
    }

    /// The pattern of any of `variant`'s fields: `(_)`, `(..)`, ` { .. }`,
    /// or nothing for a unit variant.
    fn fields(variant: &VariantDef) -> &'static str {
        match variant.ctor_kind() {
            Some(CtorKind::Fn) if variant.fields.len() == 1 => "(_)",
            Some(CtorKind::Fn) => "(..)",
            Some(CtorKind::Const) => "",
            None => " { .. }",
        }
    }
}
