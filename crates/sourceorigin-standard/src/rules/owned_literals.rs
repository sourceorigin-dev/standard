//! `owned-literals`: the enums `standard.toml` lists own their values, so
//! code names their variants rather than writing the strings.

use std::collections::BTreeMap;

use proc_macro2::{Delimiter, Ident, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Expr, Lit, Meta, Token};

use super::source::Source;
use super::walk::{Found, Inspect, Scope};
use super::{Finding, Repository};
use crate::config::{self, Listed};

/// A `#[serde(rename_all = "…")]` case that spells a `_`; serde's other
/// cases spell none, so the rule reads no value from them.
#[derive(Clone, Copy)]
enum Case {
    Snake,
    ScreamingSnake,
}

impl Case {
    /// The case `rename_all` names, if it spells a `_`.
    fn of(name: &str) -> Option<Self> {
        match name {
            "snake_case" => Some(Self::Snake),
            "SCREAMING_SNAKE_CASE" => Some(Self::ScreamingSnake),
            _ => None,
        }
    }

    /// `variant`, a variant's name, as serde spells it in this case.
    fn apply(self, variant: &str) -> String {
        let mut snake = String::new();
        for (index, character) in variant.char_indices() {
            if index > 0 && character.is_uppercase() {
                snake.push('_');
            }
            snake.push(character.to_ascii_lowercase());
        }
        match self {
            Self::Snake => snake,
            Self::ScreamingSnake => snake.to_ascii_uppercase(),
        }
    }
}

/// An item's attributes, read for what serde makes of it.
trait SerdeAttributes {
    /// The string `key` takes in a `#[serde(...)]` among them, such as the
    /// `"x"` of `rename = "x"`.
    fn serde(&self, key: &str) -> Option<String>;
}

impl SerdeAttributes for [syn::Attribute] {
    fn serde(&self, key: &str) -> Option<String> {
        self.iter()
            .filter(|attribute| attribute.path().is_ident("serde"))
            .filter_map(|attribute| {
                attribute
                    .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                    .ok()
            })
            .flatten()
            .find_map(|meta| match meta {
                Meta::NameValue(pair) if pair.path.is_ident(key) => match pair.value {
                    Expr::Lit(syn::ExprLit {
                        lit: Lit::Str(value),
                        ..
                    }) => Some(value.value()),
                    _ => None,
                },
                _ => None,
            })
    }
}

/// The string literals of a macro's tokens, which the compiler hasn't
/// expanded, outside attributes such as doc comments.
#[derive(Default)]
struct MacroLiterals {
    /// Each literal, with the identifier last before it, as `Variant` is
    /// in `Variant => "value"`.
    literals: Vec<(Option<Ident>, syn::LitStr)>,
    /// Whether the tokens hold the keyword `enum`, declaring one.
    declares_enum: bool,
    /// The identifier read last.
    last: Option<Ident>,
}

impl MacroLiterals {
    /// Reads `tokens`.
    fn of(tokens: TokenStream) -> Self {
        let mut literals = Self::default();
        literals.read(tokens);
        literals
    }

    /// Reads `tokens`, and the groups among them.
    fn read(&mut self, tokens: TokenStream) {
        let mut attribute = false;
        for token in tokens {
            match token {
                TokenTree::Punct(punct) => attribute = punct.as_char() == '#',
                TokenTree::Group(group) => {
                    if !(attribute && group.delimiter() == Delimiter::Bracket) {
                        self.read(group.stream());
                    }
                    attribute = false;
                }
                TokenTree::Ident(ident) => {
                    self.declares_enum |= ident == "enum";
                    self.last = Some(ident);
                    attribute = false;
                }
                TokenTree::Literal(literal) => {
                    if let Lit::Str(text) = Lit::new(literal) {
                        self.literals.push((self.last.clone(), text));
                    }
                    attribute = false;
                }
            }
        }
    }
}

/// A listed enum, as the walk of its module's files finds it.
struct Owner<'a> {
    /// The module that declares it, such as `my_api::error`.
    module: &'a str,
    /// Its name.
    name: &'a str,
    /// Whether a file of its module declares it.
    declared: bool,
    /// Each of its values holding a `_`, with the variant it is, such as
    /// `ErrorCode::NotFound`.
    values: Vec<(String, String)>,
}

impl<'a> Owner<'a> {
    /// An enum named `name` in `module`, not found yet.
    fn new(module: &'a str, name: &'a str) -> Self {
        Self {
            module,
            name,
            declared: false,
            values: Vec::new(),
        }
    }

    /// Records `value` as the variant `variant`'s, when it holds a `_`.
    fn add(&mut self, value: String, variant: &impl ToString) {
        if value.contains('_') {
            self.values
                .push((value, format!("{}::{}", self.name, variant.to_string())));
        }
    }

    /// Finds `enum <name> { … }` in a macro's `tokens`, at any depth, and
    /// records each string literal of its body as the value of the variant
    /// named last before it, as in `Variant => "value"`.
    fn scan(&mut self, tokens: TokenStream) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            match (token, tokens.get(index + 1), tokens.get(index + 2)) {
                (
                    TokenTree::Ident(keyword),
                    Some(TokenTree::Ident(name)),
                    Some(TokenTree::Group(body)),
                ) if keyword == "enum"
                    && name == self.name
                    && body.delimiter() == Delimiter::Brace =>
                {
                    self.declared = true;
                    for (variant, value) in MacroLiterals::of(body.stream()).literals {
                        if let Some(variant) = variant {
                            self.add(value.value(), &variant);
                        }
                    }
                }
                (TokenTree::Group(group), ..) => self.scan(group.stream()),
                _ => {}
            }
        }
    }
}

impl<'ast> Visit<'ast> for Owner<'_> {
    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        if item.ident == self.name {
            self.declared = true;
            let case = item
                .attrs
                .serde("rename_all")
                .and_then(|name| Case::of(&name));
            for variant in &item.variants {
                let value = variant
                    .attrs
                    .serde("rename")
                    .or_else(|| case.map(|case| case.apply(&variant.ident.to_string())));
                if let Some(value) = value {
                    self.add(value, &variant.ident);
                }
            }
        }
        visit::visit_item_enum(self, item);
    }

    fn visit_macro(&mut self, call: &'ast syn::Macro) {
        self.scan(call.tokens.clone());
    }
}

/// The values the listed enums own, each with the variants that are it.
#[derive(Default)]
struct OwnedLiterals(BTreeMap<String, Vec<String>>);

impl OwnedLiterals {
    /// Records `text`, a string literal at `line`, when it is an owned
    /// value or holds one between single quotes.
    fn check(&self, text: &str, line: usize, found: &mut Found<'_>) {
        for part in text.split('\'') {
            if let Some(variants) = self.0.get(part) {
                found.push(
                    line,
                    format!(
                        "\"{part}\" is the value of `{}`, which `owned-literals` in {} \
                         lists: name the variant instead, and bind it as a parameter in SQL",
                        variants.join("` or `"),
                        config::PATH
                    ),
                );
            }
        }
    }
}

impl Inspect for OwnedLiterals {
    fn literal(&mut self, literal: &syn::LitStr, scope: Scope, found: &mut Found<'_>) {
        if !scope.test {
            self.check(&literal.value(), literal.span().start().line, found);
        }
    }

    fn macro_call(&mut self, call: &syn::Macro, scope: Scope, found: &mut Found<'_>) {
        let parsed = call
            .parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
            .is_ok();
        if scope.test || parsed {
            return;
        }
        let body = MacroLiterals::of(call.tokens.clone());
        if !body.declares_enum {
            for (_, literal) in body.literals {
                self.check(&literal.value(), literal.span().start().line, found);
            }
        }
    }
}

impl Repository {
    /// Each string literal outside test code, generated files and the
    /// listed enums' modules that is, or holds between single quotes, a
    /// value of an enum `owned-literals` lists, and each entry naming no
    /// enum with such a value.
    pub(super) fn owned_literals(&self) -> Vec<Finding> {
        let mut owned = OwnedLiterals::default();
        let mut modules = Vec::new();
        let mut findings = Vec::new();
        for entry in &self.config.owned_literals {
            match self.owner(entry) {
                Ok(listed) => {
                    modules.push(listed.module);
                    for (value, variant) in listed.values {
                        owned.0.entry(value).or_default().push(variant);
                    }
                }
                Err(message) => findings.push(Finding {
                    path: config::PATH.into(),
                    line: entry.line,
                    message,
                }),
            }
        }
        if !owned.0.is_empty() {
            for source in self.sources.iter().filter(|source| {
                !source.generated && !modules.iter().any(|module| self.in_module(source, module))
            }) {
                findings.extend(self.walk(source, &mut owned));
            }
        }
        findings
    }

    /// The enum `entry` names, with its values holding a `_`, or why the
    /// entry names none.
    fn owner<'a>(&self, entry: &'a Listed) -> Result<Owner<'a>, String> {
        let listed = &entry.value;
        let Some((module, name)) = listed.rsplit_once("::") else {
            return Err(format!(
                "`{listed}` in `owned-literals` names no module: write it as `<module>::<enum>`"
            ));
        };
        let mut owner = Owner::new(module, name);
        for source in self
            .sources
            .iter()
            .filter(|source| self.in_module(source, module))
        {
            owner.visit_file(&source.syntax);
        }
        if !owner.declared {
            Err(format!(
                "`{listed}` is in `owned-literals`, but module `{module}` declares no enum \
                 `{name}`: name the enum by the module that declares it"
            ))
        } else if owner.values.is_empty() {
            Err(format!(
                "`{listed}` is in `owned-literals`, but none of its values holds a `_`, \
                 which the rule reads: remove it"
            ))
        } else {
            Ok(owner)
        }
    }

    /// Whether `source` is a file of `module`, such as `my_api::error`.
    fn in_module(&self, source: &Source, module: &str) -> bool {
        self.workspace
            .modules
            .of_file(&source.path)
            .iter()
            .any(|path| path.join("::") == module)
    }
}
