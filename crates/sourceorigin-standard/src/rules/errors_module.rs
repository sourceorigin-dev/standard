//! `errors-module`: a crate's `Error` lives in its `errors` module, public,
//! beside the `Result` that names it.

use std::path::Path;

use syn::punctuated::Punctuated;
use syn::{GenericArgument, GenericParam, Item, PathArguments, Token, Type, Visibility};

use super::source::Source;
use super::walk::{Found, Inspect, Scope};
use super::{Finding, Repository};

/// The alias a crate's errors module declares, as a fix writes it.
const RESULT: &str = "pub type Result<T, E = Error> = std::result::Result<T, E>;";

/// An [`Inspect`] that finds each `enum Error` deriving `Error` outside
/// test code, in a file of a library whose errors module is `module`.
struct CrateErrors<'a> {
    /// The library's errors module, such as `crates/core/src/errors.rs`.
    module: &'a Path,
    /// Whether the file walked is it.
    in_module: bool,
    /// Whether the file walked declares a `Result` naming its `Error`.
    has_result: bool,
}

impl Inspect for CrateErrors<'_> {
    fn item_enum(&mut self, item: &syn::ItemEnum, scope: Scope, found: &mut Found<'_>) {
        if scope.test || item.ident != "Error" || !Self::derives_error(item) {
            return;
        }
        let line = item.ident.span().start().line;
        if !self.in_module {
            found.push(
                line,
                format!(
                    "a crate's `Error` lives in `{}`: move it there, beside `{RESULT}`",
                    self.module.display()
                ),
            );
            return;
        }
        if !matches!(item.vis, Visibility::Public(_)) {
            found.push(
                line,
                "the crate's `Error` is part of its API: make it `pub`",
            );
        }
        if !self.has_result {
            found.push(
                line,
                format!("declare the crate's `Result` beside `Error`: `{RESULT}`"),
            );
        }
    }
}

impl CrateErrors<'_> {
    /// Whether `item` derives a trait named `Error`, such as
    /// `thiserror::Error`.
    fn derives_error(item: &syn::ItemEnum) -> bool {
        item.attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("derive"))
            .filter_map(|attribute| {
                attribute
                    .parse_args_with(Punctuated::<syn::Path, Token![,]>::parse_terminated)
                    .ok()
            })
            .flatten()
            .any(|path| {
                path.segments
                    .last()
                    .is_some_and(|segment| segment.ident == "Error")
            })
    }

    /// Whether `ty` is the errors module's own `Error`, as that module
    /// names it: `Error`, `self::Error` or `crate::errors::Error`.
    fn names_error(ty: &Type) -> bool {
        let Type::Path(syn::TypePath {
            qself: None, path, ..
        }) = ty
        else {
            return false;
        };
        let names: Vec<String> = path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        path.leading_colon.is_none()
            && matches!(
                names.as_slice(),
                ["Error"] | ["self", "Error"] | ["crate", "errors", "Error"]
            )
    }
}

impl Source {
    /// Whether the file declares a generic `pub type Result` whose error is
    /// its own `Error`, as its argument or its default, such as
    /// `Result<T> = std::result::Result<T, Error>` or `Result<T, E = Error>`.
    fn has_result(&self) -> bool {
        self.syntax.items.iter().any(|item| {
            let Item::Type(alias) = item else {
                return false;
            };
            let defaults_to_error = alias.generics.params.iter().any(|param| {
                matches!(param, GenericParam::Type(param)
                    if param.default.as_ref().is_some_and(|(_, ty)| CrateErrors::names_error(ty)))
            });
            let names_it = matches!(&*alias.ty, Type::Path(ty) if ty.path.segments.last()
                .is_some_and(|segment| matches!(&segment.arguments,
                    PathArguments::AngleBracketed(arguments) if arguments.args.iter().any(
                        |argument| matches!(argument, GenericArgument::Type(ty)
                            if CrateErrors::names_error(ty))))));
            alias.ident == "Result"
                && matches!(alias.vis, Visibility::Public(_))
                && !alias.generics.params.is_empty()
                && (defaults_to_error || names_it)
        })
    }
}

impl Repository {
    /// Each library's `enum Error`, in the modules its library target
    /// reaches, that lives outside `src/errors.rs` (or `src/errors/mod.rs`),
    /// isn't `pub`, or has no `Result` beside it. None while `standard.toml`
    /// doesn't set `errors-module = true`.
    pub(super) fn errors_module(&self) -> Vec<Finding> {
        if !self.config.errors_module {
            return Vec::new();
        }
        let metadata = &self.workspace.metadata;
        let mut findings = Vec::new();
        for source in &self.sources {
            if !self.workspace.modules.in_library(&source.path) {
                continue;
            }
            let Some(src) = metadata
                .package_of(&source.path.to_string_lossy())
                .and_then(|package| package.manifest_path.parent())
                .map(|dir| metadata.relative(dir).join("src"))
            else {
                continue;
            };
            let file = src.join("errors.rs");
            let in_module = source.path == file || source.path == src.join("errors/mod.rs");
            let mut errors = CrateErrors {
                module: &file,
                in_module,
                has_result: in_module && source.has_result(),
            };
            findings.extend(self.walk(source, &mut errors));
        }
        findings
    }
}
