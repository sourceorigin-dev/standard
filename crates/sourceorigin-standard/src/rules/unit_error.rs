//! `unit-error`: a fallible operation says what failed, never with `()`.

use syn::{GenericArgument, PathArguments, Type};

use super::walk::{Found, Inspect, Scope};
use super::{Finding, Repository};

/// What to write instead of `()` as an error.
const FIX: &str = "an error of `()` says nothing of what failed: return an error type that \
                   does, or an `Option` when absence is the only failure";

/// An [`Inspect`] that finds each `Result<_, ()>`, and each impl's
/// `type Err = ()` or `type Error = ()`, outside test code.
struct UnitErrors;

impl Inspect for UnitErrors {
    fn type_path(&mut self, path: &syn::TypePath, scope: Scope, found: &mut Found<'_>) {
        let Some(last) = path.path.segments.last() else {
            return;
        };
        if scope.test || last.ident != "Result" {
            return;
        }
        if let PathArguments::AngleBracketed(arguments) = &last.arguments
            && let Some(GenericArgument::Type(error)) = arguments.args.iter().nth(1)
            && Self::unit(error)
        {
            found.push(
                last.ident.span().start().line,
                format!("`Result<_, ()>`: {FIX}"),
            );
        }
    }

    fn impl_type(&mut self, item: &syn::ImplItemType, scope: Scope, found: &mut Found<'_>) {
        if !scope.test && (item.ident == "Err" || item.ident == "Error") && Self::unit(&item.ty) {
            found.push(
                item.ident.span().start().line,
                format!("`type {} = ()`: {FIX}", item.ident),
            );
        }
    }
}

impl UnitErrors {
    /// Whether `ty` is `()`.
    fn unit(ty: &Type) -> bool {
        matches!(ty, Type::Tuple(tuple) if tuple.elems.is_empty())
    }
}

impl Repository {
    /// Each `Result<_, ()>`, and each impl's `type Err = ()` or
    /// `type Error = ()`, outside test code and generated files.
    pub(super) fn unit_error(&self) -> Vec<Finding> {
        self.sources
            .iter()
            .filter(|source| !source.generated)
            .flat_map(|source| self.walk(source, &mut UnitErrors))
            .collect()
    }
}
