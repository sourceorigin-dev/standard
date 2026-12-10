//! The justfile's modules, as `just --dump --dump-format json` lists them,
//! to tell a recipe path such as `web test` from a recipe's arguments.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::JustDumpError;
use crate::workspace::Workspace;

/// The options with which `just` only prints information, and runs no
/// recipe.
const INFORMATIONAL: &[&str] = &[
    "--list",
    "-l",
    "--summary",
    "--version",
    "-V",
    "--help",
    "-h",
    "--dump",
    "--evaluate",
    "--variables",
    "--groups",
    "--changelog",
];

/// A justfile, or one of its modules: the modules and recipes it holds.
/// With no justfile it holds nothing.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct Modules {
    /// Each module, by its name.
    #[serde(default)]
    modules: BTreeMap<String, Modules>,
    /// Each recipe, by its name, as `just` describes it.
    #[serde(default)]
    recipes: BTreeMap<String, serde_json::Value>,
}

impl Modules {
    /// The justfile, or module, holding `modules` and the recipes named
    /// `recipes`.
    pub(crate) fn new(
        modules: BTreeMap<String, Self>,
        recipes: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            modules,
            recipes: recipes
                .into_iter()
                .map(|recipe| (recipe, serde_json::Value::Null))
                .collect(),
        }
    }

    /// The modules of the justfile under `root`, none when there is no
    /// justfile.
    pub(super) fn load(root: &Path) -> Result<Self, JustDumpError> {
        Ok(Workspace::new(root).just_dump()?.unwrap_or_default())
    }

    /// What the words after `just` call, redirects such as `2>&1` aside:
    /// after a module comes the module or recipe it holds, and anything else
    /// is an argument, so `just web test --fast` calls `web test` with
    /// arguments (`web::test` is `web test`). Only options, before any `--`,
    /// of which one is [`INFORMATIONAL`], as in `just --list=web`, are
    /// [`Called::Nothing`]. [`Called::Unreadable`] is no word or only other
    /// options, as in `just --quiet`; an expression where a recipe or module
    /// is expected; or a first word that is quoted, a flag, as in
    /// `just --quiet lint`, or, unless there is no justfile, neither a recipe
    /// nor a module.
    pub(super) fn call(&self, words: &[&str]) -> Called {
        let mut target = false;
        let words: Vec<&str> = words
            .iter()
            .copied()
            .filter(|word| {
                let redirect = word
                    .trim_start_matches(|c: char| c.is_ascii_digit() || c == '&')
                    .starts_with(['<', '>']);
                let skip =
                    std::mem::replace(&mut target, redirect && word.ends_with(['<', '>', '&']));
                !skip && !redirect
            })
            .collect();
        if !words.is_empty()
            && words
                .iter()
                .all(|word| word.starts_with('-') && *word != "--")
        {
            let informational = |word: &&str| {
                INFORMATIONAL.contains(&word.split_once('=').map_or(*word, |(option, _)| option))
            };
            return if words.iter().any(informational) {
                Called::Nothing
            } else {
                Called::Unreadable
            };
        }
        let mut words = words.iter().flat_map(|word| word.split("::")).peekable();
        let unlisted = self.modules.is_empty() && self.recipes.is_empty();
        let Some(first) = words.next().filter(|first| {
            !first.starts_with(['$', '"', '\'', '-']) && (unlisted || self.holds(first))
        }) else {
            return Called::Unreadable;
        };
        let mut path = vec![first];
        let mut module = self.modules.get(first);
        while let Some(current) = module
            && let Some(next) = words.next_if(|word| current.holds(word))
        {
            path.push(next);
            module = current.modules.get(next);
        }
        if module.is_some() && words.peek().is_some_and(|word| word.starts_with('$')) {
            return Called::Unreadable;
        }
        Called::Recipe {
            path: path.join(" "),
            arguments: words.next().is_some(),
        }
    }

    /// Whether it holds a module or recipe named `name`.
    fn holds(&self, name: &str) -> bool {
        self.modules.contains_key(name) || self.recipes.contains_key(name)
    }
}

/// What a `just` in a `run:` script calls.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Called {
    /// A recipe.
    Recipe {
        /// Its path through the justfile's modules, such as `web test`.
        path: String,
        /// Whether arguments follow it.
        arguments: bool,
    },
    /// No recipe: only options, one of which only prints information, such
    /// as `--version` or `--list`.
    Nothing,
    /// No recipe `check-changed` can read: an expression such as
    /// `${{ matrix.recipe }}`, a quoted word, a word that is neither a recipe
    /// nor a module of the justfile, none, or only options that don't just
    /// print information, which run a default recipe.
    Unreadable,
}
