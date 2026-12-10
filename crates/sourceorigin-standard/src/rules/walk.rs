//! A walk over a file's expressions that knows where each sits: in test
//! code, or in a `const` or `static` item or `const fn`. The rules over
//! expressions inspect files through it.

use std::path::Path;

use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Token};

use super::source::Source;
use super::test_code::TestAttributes;
use super::{Finding, Repository};

/// Where an expression sits.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Scope {
    /// In test code: a file of tests, or an item, statement, match arm,
    /// field, variant or field value `#[cfg(test)]` or a test attribute
    /// marks.
    pub(super) test: bool,
    /// In a `const` or `static` item, or a `const fn`.
    pub(super) constant: bool,
    /// The first line, from 1, of the innermost statement it sits in, its
    /// attributes included; 0 outside any.
    pub(super) statement: usize,
    /// Directly among the items of a trait impl, `impl Trait for Type`,
    /// whose docs are its trait's.
    pub(super) trait_impl: bool,
}

/// What a rule inspects as a [`Walk`] passes it. Each method sees every
/// node of its kind, in the macros whose arguments parse as expressions too,
/// and records what breaks the rule in `found`.
pub(super) trait Inspect {
    /// A function call, such as `Duration::from_secs(5)`.
    fn call(&mut self, _call: &syn::ExprCall, _scope: Scope, _found: &mut Found<'_>) {}

    /// A method call, such as `router.route("/", get(index))`.
    fn method_call(&mut self, _call: &syn::ExprMethodCall, _scope: Scope, _found: &mut Found<'_>) {}

    /// A macro invocation, such as `json!({})`.
    fn macro_call(&mut self, _call: &syn::Macro, _scope: Scope, _found: &mut Found<'_>) {}

    /// A function or method, before the nodes inside it.
    fn function(&mut self, _function: Function<'_>, _scope: Scope, _found: &mut Found<'_>) {}

    /// A type named by its path, such as `Result<(), Error>`.
    fn type_path(&mut self, _path: &syn::TypePath, _scope: Scope, _found: &mut Found<'_>) {}

    /// An associated type of an impl, such as `type Err = Error;`.
    fn impl_type(&mut self, _item: &syn::ImplItemType, _scope: Scope, _found: &mut Found<'_>) {}

    /// An attribute, inner or outer, in the scope of the item it is on;
    /// none in a macro's arguments, which the compiler hasn't expanded.
    fn attribute(&mut self, _attribute: &syn::Attribute, _scope: Scope, _found: &mut Found<'_>) {}

    /// An enum, such as `enum Error { … }`, in the scope its attributes
    /// set.
    fn item_enum(&mut self, _item: &syn::ItemEnum, _scope: Scope, _found: &mut Found<'_>) {}

    /// A string literal outside attributes, so not a doc comment.
    fn literal(&mut self, _literal: &syn::LitStr, _scope: Scope, _found: &mut Found<'_>) {}
}

/// The findings of a walk over one file.
pub(super) struct Found<'a> {
    path: &'a Path,
    findings: Vec<Finding>,
}

impl Found<'_> {
    /// Records `message` at `line` of the file, from 1.
    pub(super) fn push(&mut self, line: usize, message: impl Into<String>) {
        self.findings.push(Finding {
            path: self.path.to_owned(),
            line,
            message: message.into(),
        });
    }
}

/// A function or method.
#[derive(Clone, Copy)]
pub(super) struct Function<'a> {
    pub(super) attributes: &'a [syn::Attribute],
    pub(super) signature: &'a syn::Signature,
    /// None for a trait's method without a default, or a function an
    /// `extern` block declares.
    pub(super) body: Option<&'a syn::Block>,
}

/// A walk over one file, passing its nodes to an [`Inspect`].
struct Walk<'a, I> {
    inspect: &'a mut I,
    scope: Scope,
    /// Inside a macro's arguments.
    in_macro: bool,
    /// Inside an attribute.
    in_attribute: bool,
    found: Found<'a>,
}

impl Repository {
    /// Passes the nodes of `source` to `inspect`, the whole file test code
    /// when only test code reaches it (see `Modules::is_test`) or its inner
    /// attributes mark it, and returns the findings `inspect` records; none
    /// for a Dylint library's UI case, a lint's input that no rule reads.
    pub(super) fn walk(&self, source: &Source, inspect: &mut impl Inspect) -> Vec<Finding> {
        if self
            .workspaces()
            .any(|workspace| workspace.metadata.is_ui_case(&source.path))
        {
            return Vec::new();
        }
        let mut walk = Walk {
            inspect,
            scope: Scope {
                test: self.workspace.modules.is_test(&source.path) || source.syntax.attrs.test(),
                constant: false,
                statement: 0,
                trait_impl: false,
            },
            in_macro: false,
            in_attribute: false,
            found: Found {
                path: &source.path,
                findings: Vec::new(),
            },
        };
        walk.visit_file(&source.syntax);
        walk.found.findings
    }
}

/// A statement, read for the attributes it starts with.
trait Statement {
    /// The outer attributes before a `let`, an expression or a macro; none
    /// before an item, which sets its own scope. syn hangs an expression's
    /// on its leftmost operand, as `a` of `#[cfg(test)] a + b;`.
    fn attributes(&self) -> &[syn::Attribute];
}

impl Statement for syn::Stmt {
    fn attributes(&self) -> &[syn::Attribute] {
        let mut expression = match self {
            Self::Local(local) => return &local.attrs,
            Self::Macro(call) => return &call.attrs,
            Self::Expr(expression, _) => expression,
            Self::Item(_) => return &[],
        };
        while let Expr::Assign(syn::ExprAssign { left, .. })
        | Expr::Binary(syn::ExprBinary { left, .. })
        | Expr::Cast(syn::ExprCast { expr: left, .. }) = expression
        {
            expression = left;
        }
        macro_rules! attributes {
            ($($variant:ident)*) => {
                match expression {
                    $(Expr::$variant(node) => &node.attrs,)*
                    _ => &[],
                }
            };
        }
        attributes!(
            Array Async Await Block Break Call Closure Const Continue Field ForLoop Group If Index
            Infer Let Lit Loop Macro Match MethodCall Paren Path Range RawAddr Reference Repeat
            Return Struct Try TryBlock Tuple Unary Unsafe While Yield
        )
    }
}

/// Visits each item kind in the scope its attributes set, in a constant
/// scope where `const` holds of it, and passes the function `fn` finds in
/// it to [`Inspect::function`]. Its own items are a trait impl's where
/// `impl` holds of it. `inspect` names the [`Inspect`] method it is passed
/// to, in its own scope.
macro_rules! scoped {
    ($($visit:ident($node:ty) $(const $constant:expr)? $(, fn $function:expr)? $(, impl $trait_impl:expr)? $(, inspect $hook:ident)?;)*) => {
        $(
            fn $visit(&mut self, node: &'ast $node) {
                let outer = self.scope;
                self.scope.test |= node.attrs.test();
                $(self.scope.constant |= $constant(node);)?
                $(self.inspect.$hook(node, self.scope, &mut self.found);)?
                $(
                    let (signature, body) = $function(node);
                    let function = Function {
                        attributes: &node.attrs,
                        signature,
                        body,
                    };
                    self.inspect.function(function, self.scope, &mut self.found);
                )?
                self.scope.trait_impl = false $(|| $trait_impl(node))?;
                visit::$visit(self, node);
                self.scope = outer;
            }
        )*
    };
}

impl<'ast, I: Inspect> Visit<'ast> for Walk<'_, I> {
    scoped! {
        visit_item_mod(syn::ItemMod);
        visit_item_impl(syn::ItemImpl), impl |node: &syn::ItemImpl| node.trait_.is_some();
        visit_item_trait(syn::ItemTrait);
        visit_item_fn(syn::ItemFn)
            const |node: &syn::ItemFn| node.sig.constness.is_some(),
            fn |node: &'ast syn::ItemFn| (&node.sig, Some(&*node.block));
        visit_impl_item_fn(syn::ImplItemFn)
            const |node: &syn::ImplItemFn| node.sig.constness.is_some(),
            fn |node: &'ast syn::ImplItemFn| (&node.sig, Some(&node.block));
        visit_trait_item_fn(syn::TraitItemFn)
            const |node: &syn::TraitItemFn| node.sig.constness.is_some(),
            fn |node: &'ast syn::TraitItemFn| (&node.sig, node.default.as_ref());
        visit_foreign_item_fn(syn::ForeignItemFn),
            fn |node: &'ast syn::ForeignItemFn| (&node.sig, None);
        visit_item_struct(syn::ItemStruct);
        visit_item_enum(syn::ItemEnum), inspect item_enum;
        visit_impl_item_type(syn::ImplItemType), inspect impl_type;
        visit_item_type(syn::ItemType);
        visit_item_macro(syn::ItemMacro);
        visit_trait_item_type(syn::TraitItemType);
        visit_arm(syn::Arm);
        visit_field(syn::Field);
        visit_variant(syn::Variant);
        visit_field_value(syn::FieldValue);
        visit_item_const(syn::ItemConst) const |_| true;
        visit_item_static(syn::ItemStatic) const |_| true;
        visit_impl_item_const(syn::ImplItemConst) const |_| true;
        visit_trait_item_const(syn::TraitItemConst) const |_| true;
    }

    fn visit_attribute(&mut self, attribute: &'ast syn::Attribute) {
        if !self.in_macro {
            self.inspect
                .attribute(attribute, self.scope, &mut self.found);
        }
        let outer = std::mem::replace(&mut self.in_attribute, true);
        visit::visit_attribute(self, attribute);
        self.in_attribute = outer;
    }

    fn visit_lit_str(&mut self, literal: &'ast syn::LitStr) {
        if !self.in_attribute {
            self.inspect.literal(literal, self.scope, &mut self.found);
        }
    }

    fn visit_stmt(&mut self, statement: &'ast syn::Stmt) {
        let outer = self.scope;
        self.scope.statement = statement.span().start().line;
        self.scope.test |= statement.attributes().test();
        visit::visit_stmt(self, statement);
        self.scope = outer;
    }

    fn visit_type_path(&mut self, path: &'ast syn::TypePath) {
        self.inspect.type_path(path, self.scope, &mut self.found);
        visit::visit_type_path(self, path);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        self.inspect.call(call, self.scope, &mut self.found);
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        self.inspect.method_call(call, self.scope, &mut self.found);
        visit::visit_expr_method_call(self, call);
    }

    fn visit_macro(&mut self, call: &'ast syn::Macro) {
        self.inspect.macro_call(call, self.scope, &mut self.found);
        if let Ok(arguments) = call.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
        {
            let outer = std::mem::replace(&mut self.in_macro, true);
            for argument in &arguments {
                self.visit_expr(argument);
            }
            self.in_macro = outer;
        }
    }
}
