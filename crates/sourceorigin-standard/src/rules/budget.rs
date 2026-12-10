//! `budget`: each crate's exceptions number exactly what a committed file
//! says, so a new one always raises a number there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml::Spanned;

use super::comments;
use super::config_syntax::Unreadable;
use super::fix::{Checked, Fix};
use super::level::Level;
use super::source::{LintAttribute, Source};
use super::toml_file::TomlFile;
use super::walk::{Found, Inspect, Scope};
use super::workspace_lints::LintLevel;
use super::workspaces::CargoWorkspace;
use super::{Error, Finding, Repository};
use crate::metadata::{Metadata, TargetKind};
use crate::noun::Noun;

/// Where the budget lives, from the repository's root.
pub(super) const PATH: &str = "budget.toml";

/// The lints `clippy.toml` lets tests break, which Clippy still checks in
/// test code a feature compiles too, such as `test-util` fixtures: their
/// `#[expect]` there costs no budget.
const TEST_LINTS: [&str; 3] = ["clippy::expect_used", "clippy::panic", "clippy::dbg_macro"];

/// The [`TEST_LINTS`] a file's test code expects.
#[derive(Default)]
struct TestExpects(usize);

impl Inspect for TestExpects {
    fn attribute(&mut self, attribute: &syn::Attribute, scope: Scope, _found: &mut Found<'_>) {
        if scope.test {
            self.0 += LintAttribute::parse(attribute)
                .iter()
                .filter(|lint| lint.level == Level::Expect)
                .flat_map(|lint| &lint.lints)
                .filter(|lint| TEST_LINTS.contains(&lint.as_str()))
                .count();
        }
    }
}

/// One table of `budget.toml`: each crate's, or manifest's, ceiling for one
/// kind of exception.
#[derive(Debug, Default)]
pub(super) struct Ceilings(BTreeMap<String, Ceiling>);

/// A crate's ceiling, with its line.
#[derive(Clone, Copy, Debug)]
struct Ceiling {
    /// How many it allows.
    count: usize,
    /// Its line in `budget.toml`, from 1.
    line: usize,
}

/// `budget.toml`: per crate, the most exceptions of each kind it may hold,
/// and per manifest, the most lints it may allow. Missing, it allows none.
#[derive(Debug, Default)]
pub(super) struct Budget {
    /// `[expect]`: `#[expect]` lints.
    expect: Ceilings,
    /// `[invariant]`: `// INVARIANT:` comments.
    invariant: Ceilings,
    /// `[wall-clock]`: `// wall-clock:` comments, above tests that poll or
    /// sleep.
    wall_clock: Ceilings,
    /// `[external]`: `// EXTERNAL:` comments, each a constraint from outside
    /// the code.
    external: Ceilings,
    /// `[allow]`: lints a manifest's `[lints]` or `[workspace.lints]` sets
    /// to `allow`, by the manifest's path.
    allow: Ceilings,
}

/// `budget.toml` as written, before its spans become lines.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct File {
    /// `[expect]`.
    expect: BTreeMap<Spanned<String>, usize>,
    /// `[invariant]`.
    invariant: BTreeMap<Spanned<String>, usize>,
    /// `[wall-clock]`.
    #[serde(rename = "wall-clock")]
    wall_clock: BTreeMap<Spanned<String>, usize>,
    /// `[external]`.
    external: BTreeMap<Spanned<String>, usize>,
    /// `[allow]`.
    allow: BTreeMap<Spanned<String>, usize>,
}

/// What one table counts: its kind of exception, and what its keys name.
struct Table {
    /// Its name in `budget.toml`.
    name: &'static str,
    /// What it counts, as a violation names it.
    what: Noun,
    /// What its keys name: a crate, or a manifest.
    keys: &'static str,
}

/// `[expect]`, by crate.
const EXPECT: Table = Table {
    name: "expect",
    what: Noun {
        one: "`#[expect]` lint",
        many: "`#[expect]` lints",
    },
    keys: "crate",
};
/// `[invariant]`, by crate.
const INVARIANT: Table = Table {
    name: "invariant",
    what: Noun {
        one: "`// INVARIANT:` line",
        many: "`// INVARIANT:` lines",
    },
    keys: "crate",
};
/// `[wall-clock]`, by crate.
const WALL_CLOCK: Table = Table {
    name: "wall-clock",
    what: Noun {
        one: "`// wall-clock:` line",
        many: "`// wall-clock:` lines",
    },
    keys: "crate",
};
/// `[external]`, by crate.
const EXTERNAL: Table = Table {
    name: "external",
    what: Noun {
        one: "`// EXTERNAL:` line",
        many: "`// EXTERNAL:` lines",
    },
    keys: "crate",
};
/// `[allow]`, by manifest.
const ALLOW: Table = Table {
    name: "allow",
    what: Noun {
        one: "lint set to `allow`",
        many: "lints set to `allow`",
    },
    keys: "manifest",
};

/// A count of one key, and where its finding goes when the table doesn't
/// list it: the crate's manifest, or the manifest itself.
struct Count {
    /// How many it holds.
    count: usize,
    /// Where its finding goes.
    home: PathBuf,
}

impl Budget {
    /// Loads the budget under `root`.
    pub(super) fn load(root: &Path, unreadable: &mut Unreadable) -> Result<Self, Error> {
        let Some(file) = TomlFile::<File>::load(root, PATH, unreadable)? else {
            return Ok(Self::default());
        };
        Ok(Self {
            expect: Ceilings::of(&file, &file.value.expect),
            invariant: Ceilings::of(&file, &file.value.invariant),
            wall_clock: Ceilings::of(&file, &file.value.wall_clock),
            external: Ceilings::of(&file, &file.value.external),
            allow: Ceilings::of(&file, &file.value.allow),
        })
    }

    /// The crate or manifest whose entry is at `line` of `budget.toml`, to
    /// which a deviation scoped to crates applies.
    pub(super) fn key_at(&self, line: usize) -> Option<&str> {
        [
            &self.expect,
            &self.invariant,
            &self.wall_clock,
            &self.external,
            &self.allow,
        ]
        .into_iter()
        .flat_map(|ceilings| &ceilings.0)
        .find(|(_, ceiling)| ceiling.line == line)
        .map(|(name, _)| name.as_str())
    }
}

impl Metadata {
    /// Whether `path`, from the workspace's root, is a Dylint library's UI
    /// case: the root of an example of a crate depending on
    /// `dylint_testing`. Such a case is a test fixture, whose `#[expect]`s are
    /// what it tests.
    fn is_ui_case(&self, path: &Path) -> bool {
        let file = self.workspace_root.join(path);
        self.packages
            .iter()
            .filter(|package| {
                package
                    .dependencies
                    .iter()
                    .any(|dependency| dependency.name == "dylint_testing")
            })
            .flat_map(|package| &package.targets)
            .filter(|target| target.kind.contains(&TargetKind::Example))
            .any(|target| target.src_path == file)
    }
}

/// The lints `manifest` sets to `allow`, in `[lints]` and
/// `[workspace.lints]`, in any of TOML's forms, but, when it is a
/// workspace's `root` manifest, those its `[workspace.lints]` turns off as
/// the standard does, which `workspace-lints` requires at `allow` there.
fn allows(manifest: &toml::Table, root: bool) -> usize {
    let workspace = manifest.get("workspace");
    let dylint = workspace
        .and_then(|workspace| workspace.get("metadata"))
        .and_then(|metadata| metadata.get("dylint"))
        .is_some();
    let level = |setting: &toml::Value| {
        setting
            .as_str()
            .or_else(|| setting.get("level").and_then(toml::Value::as_str))
            .map(str::to_owned)
    };
    [
        (manifest.get("lints"), false),
        (workspace.and_then(|workspace| workspace.get("lints")), root),
    ]
    .into_iter()
    .filter_map(|(tools, exempt)| Some((tools?.as_table()?, exempt)))
    .flat_map(|(tools, exempt)| tools.iter().map(move |(tool, lints)| (tool, lints, exempt)))
    .filter_map(|(tool, lints, exempt)| Some((tool, lints.as_table()?, exempt)))
    .flat_map(|(tool, lints, exempt)| {
        lints
            .iter()
            .filter(move |(name, _)| !exempt || LintLevel::turned_off(tool, name, dylint).is_none())
    })
    .filter(|(_, setting)| level(setting).as_deref() == Some("allow"))
    .count()
}

/// Each manifest of the repository with the lints it allows: each root
/// manifest of `workspace` and `others`, and each of their crates'.
pub(super) fn manifest_allows(
    root: &Path,
    workspace: &CargoWorkspace,
    others: &[CargoWorkspace],
    unreadable: &mut Unreadable,
) -> Result<BTreeMap<String, usize>, Error> {
    let workspaces = || std::iter::once(workspace).chain(others);
    let roots: Vec<PathBuf> = workspaces()
        .map(|workspace| workspace.path(super::manifest::ROOT))
        .collect();
    let mut paths = roots.clone();
    for metadata in workspaces().map(|workspace| &workspace.metadata) {
        for package in &metadata.packages {
            paths.push(metadata.relative(&package.manifest_path).to_owned());
        }
    }
    paths.sort();
    paths.dedup();
    let mut counts = BTreeMap::new();
    for path in paths {
        if let Some(manifest) = TomlFile::<toml::Table>::load(root, &path, unreadable)? {
            counts.insert(
                path.to_string_lossy().into_owned(),
                allows(&manifest.value, roots.contains(&path)),
            );
        }
    }
    Ok(counts)
}

impl Ceilings {
    /// The ceilings `table` of `file` gives, each with its line.
    fn of(file: &TomlFile<File>, table: &BTreeMap<Spanned<String>, usize>) -> Self {
        Self(
            table
                .iter()
                .map(|(name, &count)| {
                    let line = file.line(name);
                    (name.get_ref().clone(), Ceiling { count, line })
                })
                .collect(),
        )
    }

    /// Each key of `counts` whose count isn't its budget in `table`, and
    /// each key the table lists that `counts` doesn't hold. A key the table
    /// doesn't list is reported at its home, as it has no line here.
    fn findings(&self, table: &Table, counts: &BTreeMap<String, Count>) -> Vec<Finding> {
        let Table {
            name: table,
            what,
            keys,
        } = table;
        let off = counts.iter().filter_map(|(name, count)| {
            let ceiling = self.0.get(name);
            let budget = ceiling.map_or(0, |ceiling| ceiling.count);
            let count = count.count;
            let message = match count.cmp(&budget) {
                std::cmp::Ordering::Equal => return None,
                std::cmp::Ordering::Greater => format!(
                    "`{name}` has {}, over its budget of {budget}: remove one, or \
                     raise `{name}` under `[{table}]` in {PATH}, which the owner reviews",
                    what.count(count)
                ),
                std::cmp::Ordering::Less => format!(
                    "`{name}` has {}, under its budget of {budget}: lower `{name}` \
                     under `[{table}]` in {PATH} to {count}, as `--fix` does",
                    what.count(count)
                ),
            };
            let (path, line) = ceiling.map_or_else(
                || (counts[name].home.clone(), 1),
                |ceiling| (PathBuf::from(PATH), ceiling.line),
            );
            Some(Finding {
                path,
                line,
                message,
            })
        });
        let unknown = self
            .0
            .iter()
            .filter(|(name, _)| !counts.contains_key(name.as_str()))
            .map(|(name, ceiling)| Finding {
                path: PATH.into(),
                line: ceiling.line,
                message: format!(
                    "`{name}` is no {keys} of the repository: remove it from `[{table}]`"
                ),
            });
        off.chain(unknown).collect()
    }

    /// The fixes of `table`: lower each ceiling to its key's count in
    /// `counts`, and remove each key that `counts` doesn't hold.
    fn fixes(&self, table: &Table, counts: &BTreeMap<String, Count>) -> Vec<Fix> {
        let Table {
            name: table, keys, ..
        } = *table;
        self.0
            .iter()
            .filter_map(|(name, ceiling)| {
                let key = name.clone();
                match counts.get(name.as_str()) {
                    Some(&Count { count, .. }) if count < ceiling.count => Some(Fix::toml(
                        PATH,
                        format!(
                            "lower `{name}` under `[{table}]` from {} to {count}",
                            ceiling.count
                        ),
                        move |document| {
                            if let Some(item) = document[table]
                                .as_table_like_mut()
                                .and_then(|entries| entries.get_mut(&key))
                            {
                                Fix::set(item, i64::try_from(count).unwrap_or(i64::MAX));
                            }
                        },
                    )),
                    Some(_) => None,
                    None => Some(Fix::toml(
                        PATH,
                        format!("remove `{name}`, no {keys} of the repository, from `[{table}]`"),
                        move |document| Fix::remove(&mut document[table], &key),
                    )),
                }
            })
            .collect()
    }
}

impl Repository {
    /// Whether a `mod` item's `#[path]`, in any workspace of the repository,
    /// names `path`, from the repository's root.
    pub(super) fn named_by_path(&self, path: &Path) -> bool {
        self.workspaces()
            .any(|workspace| workspace.modules.named_by_path(path))
    }

    /// Each Rust file the `budget` rule counts, with the name of the crate it
    /// counts toward: every file a crate's targets reach or that sits under its
    /// `src/`, in every workspace of the repository, except a Dylint library's
    /// UI cases.
    pub(super) fn budgeted_sources(&self) -> impl Iterator<Item = (&str, &Source)> {
        self.workspaces().flat_map(|workspace| {
            let CargoWorkspace {
                metadata, modules, ..
            } = workspace;
            self.sources.iter().filter_map(move |source| {
                if metadata.is_ui_case(&source.path) {
                    return None;
                }
                let package = metadata.package_of(&source.path.to_string_lossy())?;
                let in_src = package.manifest_path.parent().is_some_and(|dir| {
                    metadata
                        .workspace_root
                        .join(&source.path)
                        .starts_with(dir.join("src"))
                });
                (in_src || !modules.of_file(&source.path).is_empty())
                    .then_some((package.name.as_str(), source))
            })
        })
    }

    /// Each crate's count of `count` over its [`Self::budgeted_sources`].
    fn per_crate(&self, count: impl Fn(&Source) -> usize) -> BTreeMap<String, Count> {
        let mut counts = BTreeMap::new();
        for CargoWorkspace { metadata, .. } in self.workspaces() {
            for package in &metadata.packages {
                counts.entry(package.name.clone()).or_insert(Count {
                    count: 0,
                    home: metadata.relative(&package.manifest_path).to_owned(),
                });
            }
        }
        for (name, source) in self.budgeted_sources() {
            if let Some(entry) = counts.get_mut(name) {
                entry.count += count(source);
            }
        }
        counts
    }

    /// Each crate whose `#[expect]` lints, `// INVARIANT:`, `// wall-clock:`
    /// or `// EXTERNAL:` lines, and each manifest whose `allow`ed lints,
    /// don't number their
    /// budget, and each budgeted name that is none of them; nothing while
    /// `budget.toml` doesn't parse, which is `config-syntax`'s.
    pub(super) fn budget(&self) -> Checked {
        if self.unreadable.contains(PATH) {
            return Checked::default();
        }
        let expects = self.per_crate(|source| {
            let mut free = TestExpects::default();
            self.walk(source, &mut free);
            source
                .lints
                .iter()
                .filter(|lint| lint.level == Level::Expect)
                .map(|lint| lint.lints.len())
                .sum::<usize>()
                - free.0
        });
        let marked = |marker: &str| {
            self.per_crate(|source| {
                source
                    .comments
                    .iter()
                    .map(|comment| comment.lines_marked(marker))
                    .sum()
            })
        };
        let allows = self
            .manifest_allows
            .iter()
            .map(|(path, &count)| {
                let home = PathBuf::from(path);
                (path.clone(), Count { count, home })
            })
            .collect();
        let tables = [
            (&self.budget.expect, EXPECT, expects),
            (
                &self.budget.invariant,
                INVARIANT,
                marked(comments::INVARIANT),
            ),
            (
                &self.budget.wall_clock,
                WALL_CLOCK,
                marked(comments::WALL_CLOCK),
            ),
            (&self.budget.external, EXTERNAL, marked(comments::EXTERNAL)),
            (&self.budget.allow, ALLOW, allows),
        ];
        let mut checked = Checked::default();
        for (ceilings, table, counts) in &tables {
            checked.findings.extend(ceilings.findings(table, counts));
            checked.fixes.extend(ceilings.fixes(table, counts));
        }
        checked
    }
}
