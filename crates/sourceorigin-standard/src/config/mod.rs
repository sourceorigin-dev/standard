//! `standard.toml`: how a repository applies the standard.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

use globset::{GlobBuilder, GlobMatcher};
use serde::Deserialize;
use toml::Spanned;

use crate::rules::Rule;

/// Where the configuration lives, from the repository's root.
pub(crate) const PATH: &str = "standard.toml";

/// Why `standard.toml` couldn't be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// It exists but couldn't be read, or isn't UTF-8 text.
    #[error(transparent)]
    Read(#[from] crate::ReadError),
    /// It isn't valid TOML, or holds a key or value the standard doesn't
    /// know, such as a misspelled rule.
    #[error("parse {PATH}")]
    Parse {
        /// Why it doesn't parse, naming the bad key and where it is.
        #[source]
        source: toml::de::Error,
    },
    /// A `[wording]` entry prefers a spelling that holds the one it
    /// rejects as a word, which every `--fix` would write again.
    #[error(
        "{PATH}:{line}: `[wording]` prefers `{preferred}` to `{rejected}`, which it holds, so \
         every fix would write it again"
    )]
    Wording {
        /// The entry's line, from 1.
        line: usize,
        /// The spelling it rejects.
        rejected: String,
        /// The one it prefers.
        preferred: String,
    },
    /// A `[wording]` entry keeps a spelling, preferring it to itself, that
    /// no default of the crate rejects.
    #[error(
        "{PATH}:{line}: `[wording]` keeps `{spelling}`, which no default rejects: remove the \
         entry"
    )]
    KeepsNoDefault {
        /// The entry's line, from 1.
        line: usize,
        /// The spelling it keeps.
        spelling: String,
    },
    /// A deviation gives no reason.
    #[error("{PATH}:{line}: the deviation from `{rule}` needs a reason")]
    NoReason {
        /// The rule's name.
        rule: &'static str,
        /// The deviation's line, from 1.
        line: usize,
    },
    /// A scoped deviation names neither `paths` nor `crates`.
    #[error(
        "{PATH}:{line}: the deviation from `{rule}` needs `paths` or `crates`, or only a reason \
         to apply everywhere"
    )]
    NoScope {
        /// The rule's name.
        rule: &'static str,
        /// The deviation's line, from 1.
        line: usize,
    },
    /// A deviation's path glob is invalid.
    #[error("{PATH}:{line}: the deviation's path")]
    Glob {
        /// The glob's line, from 1.
        line: usize,
        /// Which glob, and why.
        #[source]
        source: globset::Error,
    },
}

/// A repository's `standard.toml`. Every key is optional; a missing file is
/// the defaults.
#[derive(Debug, Default)]
pub(crate) struct Config {
    /// The rules the repository departs from.
    pub(crate) deviations: Vec<Deviation>,
    /// Settings of `check-changed`.
    pub(crate) check_changed: CheckChanged,
    /// The modules that may expect `unsafe_code`, such as `my_crate::ffi`.
    pub(crate) unsafe_modules: Vec<Listed>,
    /// The crates whose code outside tests uses no `json!`.
    pub(crate) no_json_macro: Vec<Listed>,
    /// The modules that own HTTP paths, such as `my_app::routes`.
    pub(crate) route_modules: Vec<Listed>,
    /// The field names `tracing` events and spans never record, such as
    /// `token`.
    pub(crate) denied_fields: Vec<Listed>,
    /// The `[comments]` table.
    pub(crate) comments: Comments,
    /// The libraries that may depend on `anyhow`, as the edge of a binary.
    pub(crate) anyhow_crates: Vec<Listed>,
    /// The `[[crate-boundaries]]` entries: each a crate and the crates it
    /// must not depend on.
    pub(crate) crate_boundaries: Vec<CrateBoundary>,
    /// The lines of workflows' `run:` that may run Cargo rather than a
    /// recipe.
    pub(crate) cargo_in_ci: Vec<Listed>,
    /// The jobs of the CI workflow that watch its `ci` job from outside,
    /// such as one polling the run through the API, which `ci` can't need.
    pub(crate) ci_watchers: Vec<Listed>,
    /// The spellings the docs reject: [`DEFAULT_WORDING`], with the
    /// `[wording]` table on top.
    pub(crate) wording: Wording,
}

/// The spellings the docs reject by default, each with the one to write
/// instead: a plain word for one the docs don't need, which `--fix` can
/// swap in without rereading the sentence. Matching is case-sensitive, so
/// each comes capitalised too, as it starts a sentence. A repository's
/// `[wording]` adds to them, and keeps one by preferring it to itself.
pub(crate) const DEFAULT_WORDING: &[(&str, &str)] = &[
    ("additionally", "also"),
    ("Additionally", "Also"),
    ("crucial", "key"),
    ("Crucial", "Key"),
    ("enhance", "improve"),
    ("Enhance", "Improve"),
    ("enhanced", "improved"),
    ("Enhanced", "Improved"),
    ("enhances", "improves"),
    ("Enhances", "Improves"),
    ("enhancing", "improving"),
    ("Enhancing", "Improving"),
    ("in order to", "to"),
    ("In order to", "To"),
    ("leverage", "use"),
    ("Leverage", "Use"),
    ("leveraged", "used"),
    ("Leveraged", "Used"),
    ("leverages", "uses"),
    ("Leverages", "Uses"),
    ("leveraging", "using"),
    ("Leveraging", "Using"),
    ("pivotal", "key"),
    ("Pivotal", "Key"),
    ("utilise", "use"),
    ("Utilise", "Use"),
    ("utilised", "used"),
    ("Utilised", "Used"),
    ("utilises", "uses"),
    ("Utilises", "Uses"),
    ("utilising", "using"),
    ("Utilising", "Using"),
    ("utilize", "use"),
    ("Utilize", "Use"),
    ("utilized", "used"),
    ("Utilized", "Used"),
    ("utilizes", "uses"),
    ("Utilizes", "Uses"),
    ("utilizing", "using"),
    ("Utilizing", "Using"),
];

/// The spellings the docs reject, each with the one to write instead.
#[derive(Debug)]
pub(crate) struct Wording(BTreeMap<String, String>);

impl Default for Wording {
    /// [`DEFAULT_WORDING`].
    fn default() -> Self {
        Self(
            DEFAULT_WORDING
                .iter()
                .map(|&(rejected, preferred)| (rejected.to_owned(), preferred.to_owned()))
                .collect(),
        )
    }
}

impl Wording {
    /// The defaults with `table`, `[wording]` as written, on top: an entry
    /// replaces the default for its spelling, or drops it when it prefers
    /// the spelling to itself.
    fn with(text: &str, table: BTreeMap<Spanned<String>, String>) -> Result<Self, ConfigError> {
        let mut wording = Self::default();
        for (rejected, preferred) in table {
            let line = line_of(text, rejected.span().start);
            let rejected = rejected.into_inner();
            if rejected == preferred {
                if wording.0.remove(&rejected).is_none() {
                    return Err(ConfigError::KeepsNoDefault {
                        line,
                        spelling: rejected,
                    });
                }
                continue;
            }
            let holds = preferred
                .match_indices(&rejected)
                .any(|(start, _)| !joins_word(&preferred, start, start + rejected.len()));
            if holds {
                return Err(ConfigError::Wording {
                    line,
                    rejected,
                    preferred,
                });
            }
            wording.0.insert(rejected, preferred);
        }
        Ok(wording)
    }

    /// Each rejected spelling, with the one to write instead.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(rejected, preferred)| (rejected.as_str(), preferred.as_str()))
    }
}

/// The `[comments]` table: what comments the rules allow.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub(crate) struct Comments {
    /// `doc-lines`: the most lines of prose an item's docs may span.
    #[serde(rename = "doc-lines")]
    pub(crate) docs: usize,
    /// `block-lines`: the most lines a comment in a manifest, justfile or
    /// workflow may span.
    #[serde(rename = "block-lines")]
    pub(crate) block: usize,
    /// `file-lines`: the most comment lines a manifest, justfile or
    /// workflow may hold.
    #[serde(rename = "file-lines")]
    pub(crate) file: usize,
}

impl Default for Comments {
    /// Docs of 10 lines: piqueld's and sourceorigin's 99th percentile.
    /// Comments of 6 lines, piqueld's 95th percentile (sourceorigin's is
    /// 5), and 40 per file, piqueld's root manifest: what these cut are the
    /// 40- and 48-line headers of their CI workflows.
    fn default() -> Self {
        Self {
            docs: 10,
            block: 6,
            file: 40,
        }
    }
}

/// A crate that must not depend on the crates `forbidden` names.
#[derive(Debug)]
pub(crate) struct CrateBoundary {
    /// The workspace crate whose dependencies are checked.
    pub(crate) krate: Listed,
    /// The crates, of the workspace or not, it must not depend on.
    pub(crate) forbidden: Vec<String>,
    /// What the crate is, completing a violation's "but it …", such as
    /// `holds the shared contracts`.
    pub(crate) reason: String,
}

/// A rule the repository departs from on purpose, everywhere or only in
/// the files and crates its scope names.
#[derive(Debug)]
pub(crate) struct Deviation {
    /// The rule it departs from.
    pub(crate) rule: Rule,
    /// Why, which the file must say.
    pub(crate) reason: String,
    /// Its line in `standard.toml`, from 1.
    pub(crate) line: usize,
    /// Where it applies: `None` everywhere.
    pub(crate) scope: Option<Scope>,
}

/// Where a scoped deviation applies: to violations in a file one of `paths`
/// matches, or in a crate `crates` names.
#[derive(Debug)]
pub(crate) struct Scope {
    /// The globs of the files it applies to, each with its entry.
    pub(crate) paths: Vec<(GlobMatcher, Listed)>,
    /// The crates it applies to.
    pub(crate) crates: Vec<Listed>,
}

/// A value of a list in `standard.toml`, with its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    /// The value as written.
    pub(crate) value: String,
    /// Its line, from 1.
    pub(crate) line: usize,
}

impl Listed {
    /// `value`, parsed from the file text `text`, with the line its span
    /// starts on.
    fn new(text: &str, value: Spanned<String>) -> Self {
        Self {
            line: line_of(text, value.span().start),
            value: value.into_inner(),
        }
    }
}

/// One entry of a deviation that excuses no violation, which can go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stale {
    /// The whole deviation, at this line.
    Whole(usize),
    /// A glob of its `paths`.
    Path(Listed),
    /// A crate of its `crates`.
    Crate(Listed),
}

impl Deviation {
    /// Whether it excuses a violation in `path`, in the crate `krate`.
    pub(crate) fn excuses(&self, path: &Path, krate: Option<&str>) -> bool {
        self.scope
            .as_ref()
            .is_none_or(|scope| scope.excuses(path, krate))
    }

    /// The entries that excuse none of `excused`, the files and crates of
    /// the violations it applied to.
    pub(crate) fn stale(&self, excused: &[(&Path, Option<&str>)]) -> Vec<Stale> {
        match &self.scope {
            None if excused.is_empty() => vec![Stale::Whole(self.line)],
            None => Vec::new(),
            Some(scope) => {
                let paths = scope
                    .paths
                    .iter()
                    .filter(|(glob, _)| !excused.iter().any(|(path, _)| glob.is_match(path)))
                    .map(|(_, listed)| Stale::Path(listed.clone()));
                let crates = scope
                    .crates
                    .iter()
                    .filter(|listed| {
                        !excused
                            .iter()
                            .any(|(_, krate)| *krate == Some(listed.value.as_str()))
                    })
                    .map(|listed| Stale::Crate(listed.clone()));
                paths.chain(crates).collect()
            }
        }
    }
}

impl Scope {
    /// Whether it applies to a violation in `path`, of the crate `krate`.
    fn excuses(&self, path: &Path, krate: Option<&str>) -> bool {
        self.paths.iter().any(|(glob, _)| glob.is_match(path))
            || self
                .crates
                .iter()
                .any(|listed| Some(listed.value.as_str()) == krate)
    }
}

/// The `[check-changed]` table.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct CheckChanged {
    /// Crates that build another without depending on it, which
    /// `cargo metadata` doesn't show, such as a build script compiling a
    /// crate it embeds.
    pub(crate) builds: Vec<Builds>,
}

/// A crate that builds another without depending on it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Builds {
    /// The crate that builds `built`, so a change reaching `built` reaches
    /// it too.
    pub(crate) builder: String,
    /// The crate it builds.
    pub(crate) built: String,
}

/// `standard.toml` as written, before its spans become lines.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct File {
    /// Each rule the repository departs from, and why.
    deviations: BTreeMap<Spanned<Rule>, Written>,
    /// `[check-changed]`.
    check_changed: CheckChanged,
    /// `unsafe-modules`.
    unsafe_modules: Vec<Spanned<String>>,
    /// `no-json-macro`.
    no_json_macro: Vec<Spanned<String>>,
    /// `route-modules`.
    route_modules: Vec<Spanned<String>>,
    /// `denied-fields`.
    denied_fields: Vec<Spanned<String>>,
    /// `[comments]`.
    comments: Comments,
    /// `anyhow-crates`.
    anyhow_crates: Vec<Spanned<String>>,
    /// `[[crate-boundaries]]`.
    crate_boundaries: Vec<WrittenBoundary>,
    /// `cargo-in-ci`.
    cargo_in_ci: Vec<Spanned<String>>,
    /// `ci-watchers`.
    ci_watchers: Vec<Spanned<String>>,
    /// `[wording]`: each rejected spelling, with the one to write instead.
    wording: BTreeMap<Spanned<String>, String>,
    /// The settings of the pull request checks (`.github/workflows/pr-checks.yml`
    /// in sourceorigin-standard), which read and validate it themselves.
    #[serde(rename = "pr-checks")]
    _pr_checks: toml::Table,
}

/// A `[[crate-boundaries]]` entry as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenBoundary {
    /// The crate the boundary holds for.
    #[serde(rename = "crate")]
    krate: Spanned<String>,
    /// The crates it must not depend on.
    forbidden: Vec<String>,
    /// What the crate is, completing a violation's "but it …".
    reason: String,
}

/// A deviation as written: its reason alone, for everywhere, or a table
/// with its reason and scope.
enum Written {
    /// A bare reason: the deviation applies everywhere.
    Everywhere(String),
    /// A table: the deviation applies where its scope says.
    Scoped(WrittenScope),
}

/// A scoped deviation as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenScope {
    /// Why the repository departs from the rule.
    reason: String,
    /// Globs of the files it applies to.
    #[serde(default)]
    paths: Vec<Spanned<String>>,
    /// The crates it applies to.
    #[serde(default)]
    crates: Vec<Spanned<String>>,
}

impl<'de> Deserialize<'de> for Written {
    /// A string, or a table read as [`WrittenScope`], so its errors still
    /// name the bad key.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Written;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a reason, or a table of `reason`, `paths` and `crates`")
            }

            fn visit_str<E: serde::de::Error>(self, reason: &str) -> Result<Written, E> {
                Ok(Written::Everywhere(reason.to_owned()))
            }

            fn visit_map<M: serde::de::MapAccess<'de>>(self, map: M) -> Result<Written, M::Error> {
                WrittenScope::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(Written::Scoped)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

impl Config {
    /// Loads `standard.toml` under `root`, or the defaults when there is
    /// none.
    pub(crate) fn load(root: &Path) -> Result<Self, ConfigError> {
        match crate::File(&root.join(PATH)).text()? {
            Some(text) => Self::parse(&text),
            None => Ok(Self::default()),
        }
    }

    /// Parses `standard.toml`'s text.
    pub(crate) fn parse(text: &str) -> Result<Self, ConfigError> {
        let file: File = toml::from_str(text).map_err(|source| ConfigError::Parse { source })?;
        let listed = |value| Listed::new(text, value);
        let deviations = file
            .deviations
            .into_iter()
            .map(|(rule, written)| {
                let line = line_of(text, rule.span().start);
                let rule = rule.into_inner();
                let (reason, scope) = match written {
                    Written::Everywhere(reason) => (reason, None),
                    Written::Scoped(scope) => {
                        if scope.paths.is_empty() && scope.crates.is_empty() {
                            return Err(ConfigError::NoScope {
                                rule: rule.name(),
                                line,
                            });
                        }
                        let paths = scope
                            .paths
                            .into_iter()
                            .map(|glob| {
                                let listed = listed(glob);
                                GlobBuilder::new(&listed.value)
                                    .literal_separator(true)
                                    .build()
                                    .map(|glob| (glob.compile_matcher(), listed.clone()))
                                    .map_err(|source| ConfigError::Glob {
                                        line: listed.line,
                                        source,
                                    })
                            })
                            .collect::<Result<_, _>>()?;
                        let crates = scope.crates.into_iter().map(listed).collect();
                        (scope.reason, Some(Scope { paths, crates }))
                    }
                };
                if reason.trim().is_empty() {
                    return Err(ConfigError::NoReason {
                        rule: rule.name(),
                        line,
                    });
                }
                Ok(Deviation {
                    rule,
                    reason,
                    line,
                    scope,
                })
            })
            .collect::<Result<_, _>>()?;
        let listed = |values: Vec<Spanned<String>>| values.into_iter().map(listed).collect();
        Ok(Self {
            deviations,
            check_changed: file.check_changed,
            unsafe_modules: listed(file.unsafe_modules),
            no_json_macro: listed(file.no_json_macro),
            route_modules: listed(file.route_modules),
            denied_fields: listed(file.denied_fields),
            comments: file.comments,
            anyhow_crates: listed(file.anyhow_crates),
            crate_boundaries: file
                .crate_boundaries
                .into_iter()
                .map(|boundary| CrateBoundary {
                    krate: Listed::new(text, boundary.krate),
                    forbidden: boundary.forbidden,
                    reason: boundary.reason,
                })
                .collect(),
            cargo_in_ci: listed(file.cargo_in_ci),
            ci_watchers: listed(file.ci_watchers),
            wording: Wording::with(text, file.wording)?,
        })
    }

    /// The deviation from `rule`, if the repository departs from it.
    pub(crate) fn deviation(&self, rule: Rule) -> Option<&Deviation> {
        self.deviations
            .iter()
            .find(|deviation| deviation.rule == rule)
    }
}

/// Whether the bytes `start..end` of `text` are part of a larger word:
/// a letter, digit or `_` beside them, or an `@` or a `.` joining them
/// to one, as in an address, a domain or a file name.
pub(crate) fn joins_word(text: &str, start: usize, end: usize) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut before = text[..start].chars().rev();
    let mut after = text[end..].chars();
    let (before, beyond_before) = (before.next(), before.next());
    let (after, beyond_after) = (after.next(), after.next());
    word(before)
        || word(after)
        || before == Some('@')
        || after == Some('@')
        || before == Some('.') && word(beyond_before)
        || after == Some('.') && word(beyond_after)
}

/// The line, from 1, holding byte `offset` of `text`.
pub(crate) fn line_of(text: &str, offset: usize) -> usize {
    text.get(..offset)
        .map_or(0, |before| before.matches('\n').count())
        + 1
}
