//! `string_literal_logic`: program logic on string literals and constants.

use std::collections::BTreeSet;
use std::ops::ControlFlow;

use clippy_utils::higher::ForLoop;
use clippy_utils::res::MaybeResPath;
use clippy_utils::visitors::for_each_expr;
use clippy_utils::{find_binding_init, get_parent_expr, is_lang_item_or_ctor};
use rustc_ast::LitKind;
use rustc_hir::Safety;
use rustc_hir::attrs::lang_items::LangItem;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::{
    Arm, BinOpKind, BindingMode, Block, BodyId, Expr, ExprKind, HirId, LetStmt, MatchSource,
    Mutability, Node, Pat, PatExpr, PatExprKind, PatField, PatKind, QPath, UnOp,
};
use rustc_lint::{LateContext, LateLintPass, LintContext};
use rustc_middle::ty::{self, Clause, Ty, Unnormalized};
use rustc_span::{Span, sym};

use crate::code::Code;
use crate::report::Report;

dylint_linting::declare_lint! {
    /// Flags comparing a value against a non-empty string literal, a string
    /// `const` or `static`, or an item of an array of them that a closure or
    /// `for` loop runs over: `==`/`!=` (also `== Some("…")`), `match` arms,
    /// and the `str` methods of `METHODS` (`contains`, `strip_prefix`).
    /// Convert the value where it enters to a type that already exists for
    /// it, else to an enum of its domain's whole closed set. Free text keeps
    /// the comparison under an `#[expect]` exception.
    ///
    /// Not flagged: test and test-support code, what the crate's own macros
    /// write, and what `Exemption` covers.
    pub STRING_LITERAL_LOGIC,
    Warn,
    "program logic that compares a value against a string literal"
}

dylint_linting::declare_lint_pass!(StringLiteralLogic => [STRING_LITERAL_LOGIC]);

/// The `str` methods that test or split a string by another.
const METHODS: [&str; 8] = [
    "starts_with",
    "ends_with",
    "contains",
    "eq_ignore_ascii_case",
    "strip_prefix",
    "strip_suffix",
    "find",
    "split_once",
];

impl<'tcx> LateLintPass<'tcx> for StringLiteralLogic {
    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        if expr.span.from_expansion() {
            return;
        }
        let compared = match expr.kind {
            ExprKind::Binary(op, left, right)
                if matches!(op.node, BinOpKind::Eq | BinOpKind::Ne) =>
            {
                [(left, right), (right, left)]
                    .into_iter()
                    .find_map(|(string, value)| {
                        Self::constant(cx, string).map(|string| (value, string))
                    })
            }
            ExprKind::MethodCall(method, receiver, [argument], _)
                if METHODS.contains(&method.ident.name.as_str())
                    && cx
                        .typeck_results()
                        .expr_ty_adjusted(receiver)
                        .peel_refs()
                        .is_str() =>
            {
                Self::constant(cx, argument).map(|string| (receiver, string))
            }
            _ => None,
        };
        if let Some((value, (span, what))) = compared {
            Self::lint(
                cx,
                expr.hir_id,
                value,
                span,
                format!("comparing a value against {what}"),
            );
        }
    }

    fn check_arm(&mut self, cx: &LateContext<'tcx>, arm: &'tcx Arm<'tcx>) {
        let local_macro =
            arm.span.from_expansion() && !arm.span.in_external_macro(cx.sess().source_map());
        if !local_macro
            && let Some((span, what)) = Self::pattern(cx, arm.pat)
            && let Node::Expr(Expr {
                kind: ExprKind::Match(value, ..),
                ..
            }) = cx.tcx.parent_hir_node(arm.hir_id)
        {
            Self::lint(
                cx,
                arm.hir_id,
                value,
                span,
                format!("matching a value against {what}"),
            );
        }
    }
}

impl StringLiteralLogic {
    /// Reports `span`, a string the code at `hir_id` tests `value` against,
    /// unless `span` comes from a macro, the code is a test or test support,
    /// or `Exemption` covers the code or `value`.
    fn lint(cx: &LateContext<'_>, hir_id: HirId, value: &Expr<'_>, span: Span, message: String) {
        if span.from_expansion()
            || cx.in_tests(hir_id)
            || cx.in_test_support(hir_id)
            || Exemption::covers(cx, hir_id, value)
        {
            return;
        }
        Report::new(
            STRING_LITERAL_LOGIC,
            message,
            "convert to a type that already exists (`http::Method`, a dependency's enum) where \
             the value enters; else parse it there, in `FromStr`, `TryFrom<&str>`, serde or a \
             `parse_*` function, into an enum of the domain's whole closed set; for free text, \
             keep the comparison under the exception below. An enum of one name and a catch-all \
             is not a fix: it only moves this comparison",
        )
        .emit(cx, hir_id, span);
    }

    /// Where `expr` is a string that isn't empty, and what it is: a literal,
    /// a `&str` or `String` `const` or `static`, `Some` of either, or a
    /// binding, behind references, of an item of an array of them (see
    /// `literals`).
    fn constant(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<(Span, &'static str)> {
        match expr.kind {
            ExprKind::Unary(UnOp::Deref, inner) | ExprKind::AddrOf(_, _, inner) => {
                Self::constant(cx, inner).map(|(_, what)| (expr.span, what))
            }
            ExprKind::Path(QPath::Resolved(None, path))
                if let Res::Local(binding) = path.res
                    && Self::is_string(cx, cx.typeck_results().expr_ty(expr))
                    && Exemption::origin(cx, binding)
                        .is_some_and(|origin| Self::literals(cx, origin)) =>
            {
                Some((expr.span, "a string literal"))
            }
            ExprKind::Lit(lit) if matches!(lit.node, LitKind::Str(text, _) if !text.is_empty()) => {
                Some((expr.span, "a string literal"))
            }
            ExprKind::Path(ref path)
                if matches!(
                    cx.qpath_res(path, expr.hir_id),
                    Res::Def(
                        DefKind::Const { .. } | DefKind::AssocConst { .. } | DefKind::Static { .. },
                        _
                    )
                ) && Self::is_string(cx, cx.typeck_results().expr_ty(expr)) =>
            {
                Some((expr.span, "a string constant"))
            }
            ExprKind::Call(callee, [inner])
                if let ExprKind::Path(QPath::Resolved(None, path)) = callee.kind
                    && path.res.opt_def_id().is_some_and(|ctor| {
                        is_lang_item_or_ctor(cx, ctor, LangItem::OptionSome)
                    }) =>
            {
                Self::constant(cx, inner).map(|(_, what)| (expr.span, what))
            }
            _ => None,
        }
    }

    /// Whether `expr` is an array of strings `constant` finds, a borrow of
    /// one, or an iterator over its items (`.iter()`, `.into_iter()`,
    /// `.copied()`, `.cloned()`, `.rev()`, `.enumerate()`).
    fn literals(cx: &LateContext<'_>, expr: &Expr<'_>) -> bool {
        match expr.kind {
            ExprKind::Array(items) => {
                !items.is_empty() && items.iter().all(|item| Self::constant(cx, item).is_some())
            }
            ExprKind::MethodCall(method, inner, [], _)
                if matches!(
                    method.ident.as_str(),
                    "iter" | "into_iter" | "copied" | "cloned" | "rev" | "enumerate"
                ) =>
            {
                Self::literals(cx, inner)
            }
            ExprKind::AddrOf(_, _, inner) => Self::literals(cx, inner),
            _ => false,
        }
    }

    /// The first string literal or string constant `pat` matches, at any
    /// depth, that isn't an empty literal.
    fn pattern(cx: &LateContext<'_>, pat: &Pat<'_>) -> Option<(Span, &'static str)> {
        let mut found = None;
        pat.walk_short(|pat| {
            if let PatKind::Expr(PatExpr { kind, span, hir_id }) = pat.kind {
                found = match kind {
                    PatExprKind::Lit { lit, .. }
                        if matches!(lit.node, LitKind::Str(text, _) if !text.is_empty()) =>
                    {
                        Some((*span, "a string literal"))
                    }
                    PatExprKind::Path(path)
                        if matches!(
                            cx.qpath_res(path, *hir_id),
                            Res::Def(DefKind::Const { .. } | DefKind::AssocConst { .. }, _)
                        ) && Self::is_string(cx, cx.typeck_results().pat_ty(pat)) =>
                    {
                        Some((*span, "a string constant"))
                    }
                    _ => None,
                };
            }
            found.is_none()
        });
        found
    }

    /// Whether `ty` is `str`, `String`, or a reference to either.
    fn is_string(cx: &LateContext<'_>, ty: Ty<'_>) -> bool {
        let ty = ty.peel_refs();
        ty.is_str()
            || ty
                .ty_adt_def()
                .is_some_and(|adt| is_lang_item_or_ctor(cx, adt.did(), LangItem::String))
    }
}

/// Where comparing a value against a string is the point: code that turns
/// strings into values and back, and values from outside the crate.
///
/// That code is impls of `Display`, `Debug`, `FromStr`, `TryFrom<&str>`,
/// `TryFrom<String>`, `From<&str>`, `From<String>` and serde's traits;
/// functions bounded by a serde trait (`deserialize_with`) or named as
/// `PARSERS` says; inherent functions that take a `&str` or `String` and
/// return `Self`, `Option<Self>` or `Result<Self, _>`; and `main`; unless
/// it parses one name into an enum (`names_one`). `from_outside` says
/// which values come from outside.
struct Exemption;

/// The types of URLs and HTTP headers, by crate and name.
const WEB_TYPES: [(&str, &str); 8] = [
    ("url", "Url"),
    ("http", "Uri"),
    ("http", "Scheme"),
    ("http", "Authority"),
    ("http", "PathAndQuery"),
    ("http", "HeaderMap"),
    ("http", "HeaderName"),
    ("http", "HeaderValue"),
];

/// The methods that take a `Result`'s error, which isn't the value of a URL
/// or a header when its success is.
const ERRORS: [&str; 3] = ["err", "expect_err", "unwrap_err"];

/// The first words of the names of functions that parse or validate
/// strings, whatever they take and return: `parse`, `parse_line`, but not
/// `parsed` or `from_stream`.
const PARSERS: [&str; 5] = ["parse", "valid", "validate", "is_valid", "from_str"];

/// What the function a method call takes does to the value the call is on.
enum Effect {
    /// It tests or inspects the value, doesn't take it (`ok_or_else`,
    /// `unwrap_or_else`), takes the error instead (`map_err`), or returns
    /// another type while the call keeps the value's: the call is from
    /// outside when its receiver is.
    Keeps,
    /// It turns the value into one of another type (`map`, `and_then` to a
    /// new type): the call is from outside when the function returns such a
    /// value, or is a web type's method (`HeaderValue::to_str`).
    Replaces,
    /// It takes the value and returns one of the same type
    /// (`map(|s| s.trim())`, `and_then` from `&str` to `&str`): the call is
    /// from outside when its receiver is and the function is a closure
    /// returning such a value.
    Joins,
}

impl Effect {
    /// The effect of `function` in the method call `call` on `receiver`.
    fn of(cx: &LateContext<'_>, call: &Expr<'_>, receiver: &Expr<'_>, function: &Expr<'_>) -> Self {
        let typeck = cx.typeck_results();
        let (inputs, returned) = if let Some(body) = Exemption::closure_body(cx, function) {
            let body = cx.tcx.hir_body(body);
            let inputs = body
                .params
                .iter()
                .map(|param| typeck.pat_ty(param.pat))
                .collect();
            (inputs, typeck.expr_ty(body.value))
        } else {
            let ty = typeck.expr_ty(function);
            let sig = match *ty.kind() {
                ty::Closure(_, args) => cx
                    .tcx
                    .signature_unclosure(args.as_closure().sig(), Safety::Safe),
                _ => ty.fn_sig(cx.tcx),
            };
            let sig = cx.tcx.instantiate_bound_regions_with_erased(sig);
            let output = cx
                .tcx
                .try_normalize_erasing_regions(cx.typing_env(), Unnormalized::new_wip(sig.output()))
                .unwrap_or(sig.output());
            (sig.inputs().to_vec(), output)
        };
        let receiver = typeck.expr_ty(receiver);
        let value = Self::value_type(cx, receiver);
        let takes_value = inputs
            .first()
            .is_some_and(|input| Some(input.peel_refs()) != Self::error_type(cx, receiver));
        if returned.is_bool() || returned.is_unit() || !takes_value {
            Self::Keeps
        } else if Self::value_type(cx, typeck.expr_ty(call)) != value {
            Self::Replaces
        } else if Self::value_type(cx, returned) == value {
            Self::Joins
        } else {
            Self::Keeps
        }
    }

    /// The error type of `ty` when it is a `Result`, behind references.
    fn error_type<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> Option<Ty<'tcx>> {
        match ty.peel_refs().kind() {
            ty::Adt(adt, args) if cx.tcx.is_diagnostic_item(sym::Result, adt.did()) => {
                Some(args.type_at(1).peel_refs())
            }
            _ => None,
        }
    }

    /// `ty` behind references and the value of an `Option` or `Result`,
    /// with `String` as `str`.
    fn value_type<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> Ty<'tcx> {
        let ty = ty.peel_refs();
        match ty.kind() {
            ty::Adt(adt, args)
                if [sym::Option, sym::Result]
                    .into_iter()
                    .any(|wrapper| cx.tcx.is_diagnostic_item(wrapper, adt.did())) =>
            {
                Self::value_type(cx, args.type_at(0))
            }
            ty::Adt(adt, _) if is_lang_item_or_ctor(cx, adt.did(), LangItem::String) => {
                cx.tcx.types.str_
            }
            _ => ty,
        }
    }
}

impl Exemption {
    /// Whether the code at `hir_id`, which compares `value` against a
    /// string, sits in such code or compares such a value.
    fn covers(cx: &LateContext<'_>, hir_id: HirId, value: &Expr<'_>) -> bool {
        if Self::from_outside(cx, value) {
            return true;
        }
        let mut item = Some(cx.tcx.hir_enclosing_body_owner(hir_id).to_def_id());
        while let Some(def_id) = item {
            let exempt = match cx.tcx.def_kind(def_id) {
                DefKind::Impl { of_trait: true } => Self::parses_or_displays(cx, def_id),
                DefKind::Fn => Self::is_main(cx, def_id) || Self::parses(cx, def_id),
                DefKind::AssocFn => Self::constructor(cx, def_id) || Self::parses(cx, def_id),
                _ => false,
            };
            if exempt {
                return !Self::names_one(cx, hir_id, def_id);
            }
            item = cx.tcx.opt_parent(def_id);
        }
        false
    }

    /// Whether `item`, code `covers` exempts, is or sits in an impl for an
    /// enum of the crate, other than `Display`'s or `Debug`'s, and the
    /// function around `hir_id` names fewer than two strings: one name and a
    /// catch-all, which only moves the comparison.
    fn names_one(cx: &LateContext<'_>, hir_id: HirId, item: DefId) -> bool {
        let impl_id = match cx.tcx.def_kind(item) {
            DefKind::Impl { .. } => item,
            DefKind::AssocFn => cx.tcx.parent(item),
            _ => return false,
        };
        let DefKind::Impl { of_trait } = cx.tcx.def_kind(impl_id) else {
            return false;
        };
        if of_trait
            && matches!(
                cx.tcx
                    .item_name(cx.tcx.impl_trait_ref(impl_id).skip_binder().def_id)
                    .as_str(),
                "Display" | "Debug"
            )
        {
            return false;
        }
        let parses_enum = cx
            .tcx
            .type_of(impl_id)
            .instantiate_identity()
            .skip_norm_wip()
            .ty_adt_def()
            .is_some_and(|adt| adt.is_enum() && adt.did().is_local());
        parses_enum && Self::names(cx, hir_id) < 2
    }

    /// How many different strings the function around `hir_id`, its
    /// closures included, compares against, as `StringLiteralLogic`'s
    /// `constant` and `pattern` find them.
    fn names(cx: &LateContext<'_>, hir_id: HirId) -> usize {
        let function = cx
            .tcx
            .typeck_root_def_id(cx.tcx.hir_enclosing_body_owner(hir_id).to_def_id())
            .expect_local();
        let source_map = cx.sess().source_map();
        let mut names = BTreeSet::new();
        for_each_expr(cx.tcx, cx.tcx.hir_body_owned_by(function).value, |expr| {
            let mut found = StringLiteralLogic::constant(cx, expr)
                .into_iter()
                .collect::<Vec<_>>();
            if let ExprKind::Match(_, arms, _) = expr.kind {
                for arm in arms {
                    arm.pat.walk_always(|pat| {
                        if matches!(pat.kind, PatKind::Expr(_)) {
                            found.extend(StringLiteralLogic::pattern(cx, pat));
                        }
                    });
                }
            }
            names.extend(
                found
                    .into_iter()
                    .filter_map(|(span, _)| source_map.span_to_snippet(span).ok()),
            );
            ControlFlow::<()>::Continue(())
        });
        names.len()
    }

    /// Whether `fn_id` is the crate root's `main`, also in a test build,
    /// whose entry point is the test harness's.
    fn is_main(cx: &LateContext<'_>, fn_id: DefId) -> bool {
        cx.tcx.item_name(fn_id) == sym::main
            && cx.tcx.opt_parent(fn_id).is_some_and(DefId::is_crate_root)
    }

    /// Whether `impl_id` implements a parsing or display trait.
    fn parses_or_displays(cx: &LateContext<'_>, impl_id: DefId) -> bool {
        let trait_ref = cx.tcx.impl_trait_ref(impl_id).skip_binder();
        let trait_id = trait_ref.def_id;
        if Self::is_serde(cx, trait_id) {
            return true;
        }
        if cx.tcx.crate_name(trait_id.krate) != sym::core {
            return false;
        }
        match cx.tcx.item_name(trait_id).as_str() {
            "Display" | "Debug" | "FromStr" => true,
            "TryFrom" | "From" => StringLiteralLogic::is_string(cx, trait_ref.args.type_at(1)),
            _ => false,
        }
    }

    /// Whether `fn_id` is an inherent function that takes a `&str` or
    /// `String` and returns `Self`, `Option<Self>` or `Result<Self, _>`.
    fn constructor(cx: &LateContext<'_>, fn_id: DefId) -> bool {
        let Some(impl_id) = cx.tcx.inherent_impl_of_assoc(fn_id) else {
            return false;
        };
        let owner = cx
            .tcx
            .type_of(impl_id)
            .instantiate_identity()
            .skip_norm_wip();
        let sig = cx
            .tcx
            .fn_sig(fn_id)
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        let output = sig.output();
        let returns_self = output == owner
            || matches!(output.kind(), ty::Adt(adt, args)
                if [sym::Option, sym::Result].into_iter().any(|wrapper| cx.tcx.is_diagnostic_item(wrapper, adt.did()))
                    && args.type_at(0) == owner);
        returns_self
            && sig
                .inputs()
                .iter()
                .any(|&input| StringLiteralLogic::is_string(cx, input))
    }

    /// Whether `fn_id` parses or validates strings: its name is one of
    /// `PARSERS` or starts with one and a `_`, or it has a bound on a serde
    /// trait.
    fn parses(cx: &LateContext<'_>, fn_id: DefId) -> bool {
        let name = cx.tcx.item_name(fn_id);
        PARSERS.iter().any(|prefix| {
            name.as_str()
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
        }) || cx
            .tcx
            .param_env(fn_id)
            .caller_bounds()
            .iter()
            .filter_map(Clause::as_trait_clause)
            .any(|bound| Self::is_serde(cx, bound.def_id()))
    }

    /// Whether `expr` is a value from outside the crate: of a URL's or an
    /// HTTP header's type (`web_type`); a call that reads the environment or
    /// a command's output (`reads_outside`); a field of a struct defined
    /// outside the workspace (`std::process::Output`, a dependency's model);
    /// a `?`, index, borrow, dereference, tuple field, block or binding
    /// (`origin`) of one; a method call on one that doesn't take its error
    /// (`ERRORS`), as its function's `Effect` says or when it takes a
    /// standard library function; a `match` or `if` whose every arm that
    /// returns gives one; a call taking only such values, or of a closure
    /// returning one; or a tuple holding one and no other string.
    fn from_outside(cx: &LateContext<'_>, expr: &Expr<'_>) -> bool {
        Self::web_type(cx, cx.typeck_results().expr_ty(expr))
            || match expr.kind {
                ExprKind::MethodCall(method, receiver, arguments, _) => {
                    if cx
                        .typeck_results()
                        .type_dependent_def_id(expr.hir_id)
                        .is_some_and(|method| Self::reads_outside(cx, method))
                    {
                        return true;
                    }
                    let method = method.ident.name.as_str();
                    if ERRORS.contains(&method) {
                        return false;
                    }
                    match arguments.iter().find(|argument| {
                        matches!(
                            cx.typeck_results().expr_ty(argument).kind(),
                            ty::Closure(..) | ty::FnDef(..) | ty::FnPtr(..)
                        )
                    }) {
                        Some(function) if Self::from_std(cx, function) => {
                            Self::from_outside(cx, receiver)
                        }
                        Some(function) => match Effect::of(cx, expr, receiver, function) {
                            Effect::Keeps => Self::from_outside(cx, receiver),
                            Effect::Replaces => {
                                Self::closure_from_outside(cx, function)
                                    || Self::web_method(cx, function)
                            }
                            Effect::Joins => {
                                Self::from_outside(cx, receiver)
                                    && Self::closure_from_outside(cx, function)
                            }
                        },
                        None => Self::from_outside(cx, receiver),
                    }
                }
                ExprKind::Field(inner, _) => {
                    match cx
                        .typeck_results()
                        .expr_ty_adjusted(inner)
                        .peel_refs()
                        .kind()
                    {
                        ty::Tuple(_) => Self::from_outside(cx, inner),
                        ty::Adt(adt, _) => !cx.in_workspace(adt.did()),
                        _ => false,
                    }
                }
                ExprKind::Index(inner, _, _)
                | ExprKind::AddrOf(_, _, inner)
                | ExprKind::Unary(_, inner) => Self::from_outside(cx, inner),
                ExprKind::Match(scrutinee, _, MatchSource::TryDesugar(_)) => {
                    matches!(scrutinee.kind, ExprKind::Call(_, [inner]) if Self::from_outside(cx, inner))
                }
                ExprKind::Block(
                    Block {
                        expr: Some(tail), ..
                    },
                    _,
                ) => Self::from_outside(cx, tail),
                ExprKind::Match(_, arms, MatchSource::Normal) => {
                    Self::all_from_outside(cx, arms.iter().map(|arm| arm.body))
                }
                ExprKind::If(_, then, Some(otherwise)) => {
                    Self::all_from_outside(cx, [then, otherwise].into_iter())
                }
                ExprKind::Call(callee, arguments) => {
                    matches!(*cx.typeck_results().expr_ty(callee).kind(),
                        ty::FnDef(function, _) if Self::reads_outside(cx, function))
                        || Self::all_from_outside(cx, arguments.iter())
                        || Self::closure_from_outside(cx, callee)
                }
                ExprKind::Tup(values) => {
                    values.iter().any(|value| Self::from_outside(cx, value))
                        && values.iter().all(|value| {
                            Self::from_outside(cx, value) || !Self::holds_string(cx, value)
                        })
                }
                _ => expr.res_local_id().is_some_and(|binding| {
                    Self::origin(cx, binding).is_some_and(|origin| Self::from_outside(cx, origin))
                }),
            }
    }

    /// Whether `fn_id` reads the environment or a command's output: it is a
    /// function of `std::env` (`var`, `vars`, `args`), or a function of the
    /// crate that calls one or reads a field of a `std::process::Output`,
    /// such as a wrapper of `std::env::var` or of `Command::output`.
    fn reads_outside(cx: &LateContext<'_>, fn_id: DefId) -> bool {
        let of_env = |fn_id: DefId| cx.tcx.def_path_str(fn_id).starts_with("std::env::");
        if of_env(fn_id) {
            return true;
        }
        let Some(local) = fn_id.as_local() else {
            return false;
        };
        let Some(body) = cx.tcx.hir_maybe_body_owned_by(local) else {
            return false;
        };
        let typeck = cx.tcx.typeck(local);
        for_each_expr(cx.tcx, body.value, |expr| match expr.kind {
            ExprKind::Call(callee, _)
                if let ExprKind::Path(QPath::Resolved(None, path)) = callee.kind
                    && path.res.opt_def_id().is_some_and(of_env) =>
            {
                ControlFlow::Break(())
            }
            ExprKind::Field(inner, _)
                if typeck
                    .expr_ty_adjusted(inner)
                    .peel_refs()
                    .ty_adt_def()
                    .is_some_and(|adt| {
                        cx.tcx.def_path_str(adt.did()) == "std::process::Output"
                    }) =>
            {
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        })
        .is_some()
    }

    /// Whether `values` has a value that returns, and each one that returns
    /// is from outside the crate.
    fn all_from_outside<'hir>(
        cx: &LateContext<'_>,
        values: impl Iterator<Item = &'hir Expr<'hir>>,
    ) -> bool {
        let mut values = values
            .filter(|value| !cx.typeck_results().expr_ty(value).is_never())
            .peekable();
        values.peek().is_some() && values.all(|value| Self::from_outside(cx, value))
    }

    /// Whether the type of `value` holds a string anywhere.
    fn holds_string(cx: &LateContext<'_>, value: &Expr<'_>) -> bool {
        cx.typeck_results().expr_ty(value).walk().any(|part| {
            part.as_type()
                .is_some_and(|ty| StringLiteralLogic::is_string(cx, ty))
        })
    }

    /// Whether the body that declares `binding` assigns to it.
    fn reassigned(cx: &LateContext<'_>, binding: HirId) -> bool {
        let body = cx
            .tcx
            .hir_body_owned_by(cx.tcx.hir_enclosing_body_owner(binding));
        for_each_expr(cx.tcx, body.value, |expr| match expr.kind {
            ExprKind::Assign(place, ..) | ExprKind::AssignOp(_, place, _)
                if place.res_local_id() == Some(binding) =>
            {
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        })
        .is_some()
    }

    /// Whether `callee` is a closure, or a binding of one, that returns a
    /// value from outside the crate.
    fn closure_from_outside(cx: &LateContext<'_>, callee: &Expr<'_>) -> bool {
        Self::closure_body(cx, callee)
            .is_some_and(|body| Self::from_outside(cx, cx.tcx.hir_body(body).value))
    }

    /// Whether `function` names a function of the standard library, such as
    /// `str::trim`, `String::from` or `char::is_whitespace`. Most transform
    /// or test the value they are given, so the call is judged by its
    /// receiver.
    fn from_std(cx: &LateContext<'_>, function: &Expr<'_>) -> bool {
        match *cx.typeck_results().expr_ty(function).kind() {
            ty::FnDef(def_id, _) => matches!(
                cx.tcx.crate_name(def_id.krate).as_str(),
                "core" | "alloc" | "std"
            ),
            _ => false,
        }
    }

    /// Whether `function` names a method of a URL or HTTP header type, such
    /// as `HeaderValue::to_str`.
    fn web_method(cx: &LateContext<'_>, function: &Expr<'_>) -> bool {
        match *cx.typeck_results().expr_ty(function).kind() {
            ty::FnDef(def_id, _) => {
                let owner = cx.tcx.parent(def_id);
                matches!(cx.tcx.def_kind(owner), DefKind::Impl { .. })
                    && Self::web_type(
                        cx,
                        cx.tcx.type_of(owner).instantiate_identity().skip_norm_wip(),
                    )
            }
            _ => false,
        }
    }

    /// The body of the closure `expr` is, or that the binding `expr` names
    /// holds.
    fn closure_body(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<BodyId> {
        if let ExprKind::Closure(closure) = expr.kind {
            return Some(closure.body);
        }
        match find_binding_init(cx, expr.res_local_id()?)?.kind {
            ExprKind::Closure(closure) => Some(closure.body),
            _ => None,
        }
    }

    /// Whether `ty`, behind references and the value of an `Option` or
    /// `Result`, is one of `WEB_TYPES`.
    fn web_type(cx: &LateContext<'_>, ty: Ty<'_>) -> bool {
        match ty.peel_refs().kind() {
            ty::Adt(adt, args)
                if [sym::Option, sym::Result]
                    .into_iter()
                    .any(|wrapper| cx.tcx.is_diagnostic_item(wrapper, adt.did())) =>
            {
                Self::web_type(cx, args.type_at(0))
            }
            ty::Adt(adt, _) => {
                let web_type = (
                    cx.tcx.crate_name(adt.did().krate),
                    cx.tcx.item_name(adt.did()),
                );
                WEB_TYPES.iter().any(|&(krate, name)| {
                    web_type.0.as_str() == krate && web_type.1.as_str() == name
                })
            }
            _ => false,
        }
    }

    /// The value `binding` holds: its initialiser, the value its `let`,
    /// `if let` or `match` pattern destructures outside an `Err(…)`, what its
    /// `for` loop runs over, or the receiver of the method its closure is
    /// passed to when it is the closure's parameter. `None` when the body
    /// assigns to it, or it binds a `Result`'s error.
    fn origin<'tcx>(cx: &LateContext<'tcx>, binding: HirId) -> Option<&'tcx Expr<'tcx>> {
        if let Some(init) = find_binding_init(cx, binding) {
            return Some(init);
        }
        if !matches!(
            cx.tcx.hir_node(binding),
            Node::Pat(Pat {
                kind: PatKind::Binding(BindingMode(_, Mutability::Not), ..),
                ..
            })
        ) && Self::reassigned(cx, binding)
        {
            return None;
        }
        let mut parents = cx.tcx.hir_parent_iter(binding).map(|(_, node)| node);
        let mut parent = parents.next();
        while let Some(Node::Pat(pat) | Node::PatField(&PatField { pat, .. })) = parent {
            if let PatKind::TupleStruct(path, ..) = &pat.kind
                && cx
                    .qpath_res(path, pat.hir_id)
                    .opt_def_id()
                    .is_some_and(|ctor| is_lang_item_or_ctor(cx, ctor, LangItem::ResultErr))
            {
                return None;
            }
            parent = parents.next();
        }
        match parent {
            Some(Node::LetStmt(LetStmt {
                init: Some(init), ..
            })) => Some(init),
            Some(Node::Expr(Expr {
                kind: ExprKind::Let(let_expr),
                ..
            })) => Some(let_expr.init),
            Some(Node::Arm(_)) => match parents.next() {
                Some(Node::Expr(Expr {
                    kind: ExprKind::Match(_, _, MatchSource::ForLoopDesugar),
                    ..
                })) => parents
                    .find_map(|node| match node {
                        Node::Expr(expr) => ForLoop::hir(expr),
                        _ => None,
                    })
                    .map(|for_loop| for_loop.arg),
                Some(Node::Expr(Expr {
                    kind: ExprKind::Match(scrutinee, ..),
                    ..
                })) => Some(scrutinee),
                _ => None,
            },
            Some(Node::Param(_)) => {
                if let Some(Node::Expr(closure)) =
                    parents.find(|node| matches!(node, Node::Expr(_)))
                    && matches!(closure.kind, ExprKind::Closure(_))
                    && let Some(Expr {
                        kind: ExprKind::MethodCall(_, receiver, ..),
                        ..
                    }) = get_parent_expr(cx, closure)
                {
                    Some(receiver)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Whether `def_id` is serde's, which re-exports `serde_core`'s traits.
    fn is_serde(cx: &LateContext<'_>, def_id: DefId) -> bool {
        matches!(
            cx.tcx.crate_name(def_id.krate).as_str(),
            "serde" | "serde_core"
        )
    }
}
