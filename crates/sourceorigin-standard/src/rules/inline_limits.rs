//! `inline-limits`: limits, timeouts and sizes are named constants.

use syn::{Expr, ExprCall, Lit};

use super::walk::{Found, Inspect, Scope};
use super::{Finding, Repository};

/// An [`Inspect`] that finds each `Duration::from_*` of literals outside
/// test code and constants.
struct Durations;

impl Inspect for Durations {
    fn call(&mut self, call: &ExprCall, scope: Scope, found: &mut Found<'_>) {
        if scope.test || scope.constant {
            return;
        }
        let Expr::Path(function) = &*call.func else {
            return;
        };
        let segments: Vec<String> = function
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        let [.., ty, constructor] = segments.as_slice() else {
            return;
        };
        if ty != "Duration"
            || !constructor.starts_with("from_")
            || !call.args.iter().all(Self::is_literal)
        {
            return;
        }
        found.push(
            function
                .path
                .segments
                .first()
                .map_or(1, |segment| segment.ident.span().start().line),
            format!(
                "`Duration::{constructor}` with a literal is an inline limit: make it a \
                 named `const` with a doc comment"
            ),
        );
    }
}

impl Durations {
    /// Whether `expr` is a number, or arithmetic on numbers.
    fn is_literal(expr: &Expr) -> bool {
        match expr {
            Expr::Lit(literal) => matches!(literal.lit, Lit::Int(_) | Lit::Float(_)),
            Expr::Binary(binary) => {
                Self::is_literal(&binary.left) && Self::is_literal(&binary.right)
            }
            Expr::Unary(unary) => Self::is_literal(&unary.expr),
            Expr::Paren(paren) => Self::is_literal(&paren.expr),
            _ => false,
        }
    }
}

impl Repository {
    /// Each `Duration::from_*` with a literal outside a `const` or
    /// `static` item, a `const fn` and test code.
    pub(super) fn inline_limits(&self) -> Vec<Finding> {
        self.sources
            .iter()
            .filter(|source| !source.generated)
            .flat_map(|source| self.walk(source, &mut Durations))
            .collect()
    }
}
