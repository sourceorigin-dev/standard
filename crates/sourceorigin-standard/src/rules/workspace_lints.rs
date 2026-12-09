//! `workspace-lints`: every crate inherits the workspace's lints, which all
//! warn, but the Clippy lints the standard turns off, which are `allow`.

use super::Finding;
use super::fix::{Checked, Fix};
use super::level::Level;
use super::manifest::{ROOT, RootManifest, Setting};
use super::toml_file::TomlFile;
use super::workspaces::CargoWorkspace;

/// The lints the standard requires the workspace to set to `warn`, as
/// `[workspace.lints.<tool>] <lint>`.
const REQUIRED: [(&str, &str); 13] = [
    ("rust", "unsafe_code"),
    ("rust", "missing_docs"),
    ("clippy", "all"),
    ("clippy", "pedantic"),
    ("clippy", "unwrap_used"),
    ("clippy", "expect_used"),
    ("clippy", "panic"),
    ("clippy", "todo"),
    ("clippy", "unimplemented"),
    ("clippy", "dbg_macro"),
    ("clippy", "allow_attributes"),
    ("clippy", "allow_attributes_without_reason"),
    ("clippy", "undocumented_unsafe_blocks"),
];

/// A Clippy lint the standard turns off, which the workspace sets to
/// `allow`: one it replaces with a check of its own, or one whose rule it
/// doesn't hold.
pub(super) struct TurnedOff {
    /// Its name in `[workspace.lints.clippy]`.
    lint: &'static str,
    /// Whether the check that replaces it is a Dylint lint, which only a
    /// workspace whose `[workspace.metadata.dylint]` loads the lints runs:
    /// one that doesn't keeps Clippy's.
    dylint: bool,
    /// Why, as a violation says it after "the standard", such as "replaces
    /// it with the rule `parent-mod-rs`".
    why: &'static str,
}

/// The Clippy lints the standard turns off.
const TURNED_OFF: [TurnedOff; 3] = [
    TurnedOff {
        lint: "too_many_lines",
        dylint: false,
        why: "sets no cap on a function's length",
    },
    TurnedOff {
        lint: "map_err_ignore",
        dylint: true,
        why: "replaces it with the Dylint lint `map_err_ignore`, which spares an error that \
              carries nothing, such as tokio's `Elapsed`",
    },
    TurnedOff {
        lint: "self_named_module_files",
        dylint: false,
        why: "replaces it with the rule `parent-mod-rs`, which passes a `foo.rs` whose only child \
              modules are tests",
    },
];

/// Clippy's groups among them, which sit at a negative priority so single
/// lints can override them.
const GROUPS: [(&str, &str); 2] = [("clippy", "all"), ("clippy", "pedantic")];

impl Level {
    /// A Clippy group's setting at this level: `{ level, priority = -1 }`.
    fn group(self) -> toml_edit::Value {
        let mut group = toml_edit::InlineTable::new();
        group.insert("level", self.to_string().into());
        group.insert("priority", (-1).into());
        group.into()
    }
}

/// A lint the root manifest's `[workspace.lints]` sets.
pub(super) struct LintLevel {
    /// Its tool's table, such as `rust` or `clippy`.
    tool: String,
    /// Its name in that table, such as `panic` or `pedantic`.
    name: String,
    pub(super) level: Level,
    /// Its priority, 0 unless a table sets it.
    priority: i8,
    /// Its line in the root manifest, from 1.
    line: usize,
    /// The entry of `TURNED_OFF` that turns it off in this workspace, if any.
    turned_off: Option<&'static TurnedOff>,
}

impl LintLevel {
    /// The lints the root manifest's `[workspace.lints]` sets.
    pub(super) fn all(root: &TomlFile<RootManifest>) -> Vec<Self> {
        root.value
            .workspace
            .lints
            .iter()
            .flat_map(|(tool, lints)| {
                lints.iter().map(move |(name, setting)| {
                    let (level, priority) = match setting {
                        Setting::Level(level) => (*level, 0),
                        Setting::Table { level, priority } => (*level, *priority),
                    };
                    Self {
                        turned_off: Self::turned_off(
                            tool,
                            name.get_ref(),
                            root.value.workspace.loads_dylint(),
                        ),
                        tool: tool.clone(),
                        line: root.line(name),
                        name: name.get_ref().clone(),
                        level,
                        priority,
                    }
                })
            })
            .collect()
    }

    /// Its name as attributes write it, such as `clippy::panic`.
    pub(super) fn lint(&self) -> String {
        if self.tool == "rust" {
            self.name.clone()
        } else {
            format!("{}::{}", self.tool, self.name)
        }
    }

    /// Whether the standard requires it.
    fn required(&self) -> bool {
        REQUIRED.contains(&(self.tool.as_str(), self.name.as_str()))
    }

    /// Whether it is one of `GROUPS` at a priority that isn't negative,
    /// which Clippy's `lint_groups_priority` fails once a single lint of the
    /// group sets another level.
    fn misprioritized(&self) -> bool {
        GROUPS.contains(&(self.tool.as_str(), self.name.as_str())) && self.priority >= 0
    }

    /// The entry of `TURNED_OFF` for the lint `name` of `tool`'s table, such
    /// as `clippy`'s `too_many_lines`, in a workspace that loads the Dylint
    /// lints if `dylint` is true, or `None` if the standard doesn't turn it
    /// off there.
    pub(super) fn turned_off(tool: &str, name: &str, dylint: bool) -> Option<&'static TurnedOff> {
        TURNED_OFF
            .iter()
            .find(|off| tool == "clippy" && name == off.lint && (dylint || !off.dylint))
    }

    /// Whether the workspace allows it as an exception: it is `allow`, and
    /// not a lint the standard turns off.
    pub(super) fn allowed(&self) -> bool {
        self.level == Level::Allow && self.turned_off.is_none()
    }

    /// The level the standard sets it to, if it sets one: `warn` for a
    /// lint it requires, `allow` for one it turns off, and for any other,
    /// `warn` in place of `deny` or `forbid`.
    fn fixed(&self) -> Option<Level> {
        match (self.turned_off, self.level) {
            (Some(_), Level::Allow) => None,
            (Some(_), _) => Some(Level::Allow),
            (None, Level::Deny | Level::Forbid) => Some(Level::Warn),
            (None, _) => None,
        }
    }
}

impl CargoWorkspace {
    /// Each crate whose manifest lacks `[lints] workspace = true`, which
    /// Cargo allows only without lint tables of the crate's own; each lint
    /// the standard requires that the workspace doesn't set to `warn`; each
    /// Clippy lint it turns off that the workspace doesn't set to `allow`;
    /// each Clippy group not at a negative priority; and each other
    /// workspace lint set to neither `warn` nor `allow`. It fixes a missing
    /// `[lints]`, a `deny` or `forbid` (to `warn`), a turned-off lint that
    /// isn't `allow`, a group's priority (to -1), and a missing required or
    /// turned-off lint, which it adds; it never turns an `allow` into `warn`.
    pub(super) fn workspace_lints(&self) -> Checked {
        let crates = self
            .manifests
            .iter()
            .filter_map(|manifest| match &manifest.value.lints {
                None => Some(Finding {
                    path: manifest.path.clone(),
                    line: 1,
                    message: "no `[lints]`: add `[lints] workspace = true`".to_owned(),
                }),
                Some(lints)
                    if lints
                        .get_ref()
                        .get("workspace")
                        .and_then(toml::Value::as_bool)
                        != Some(true) =>
                {
                    Some(Finding {
                        path: manifest.path.clone(),
                        line: manifest.line(lints),
                        message: "`[lints]` declares the crate's own lints: move them to \
                              `[workspace.lints]`, and inherit those with `workspace = true`"
                            .to_owned(),
                    })
                }
                Some(_) => None,
            });
        let levels = self.lint_levels.iter().filter_map(|lint| {
            let message = match (lint.turned_off, lint.level) {
                (Some(_), Level::Allow) | (None, Level::Warn) => return None,
                (Some(off), level) => format!(
                    "`{}` is `{level}`, but the standard {}: make it `allow`",
                    lint.lint(),
                    off.why
                ),
                (None, Level::Allow) if !lint.required() => return None,
                (None, Level::Allow) => format!(
                    "`{}` is `allow`, but the standard requires it: make it `warn`",
                    lint.lint()
                ),
                (None, level @ (Level::Expect | Level::Deny | Level::Forbid)) => format!(
                    "`{}` is `{level}`: make it `warn`, which `-D warnings` makes an error",
                    lint.lint()
                ),
            };
            Some(Finding {
                path: self.path(ROOT),
                line: lint.line,
                message,
            })
        });
        let priorities = self
            .lint_levels
            .iter()
            .filter(|lint| lint.misprioritized())
            .map(|lint| Finding {
                path: self.path(ROOT),
                line: lint.line,
                message: format!(
                    "`{}` has priority {}: give it a negative priority, such as `priority = -1`, so \
                     a single lint can override it without failing Clippy's `lint_groups_priority`",
                    lint.lint(),
                    lint.priority
                ),
            });
        let inherit = self
            .manifests
            .iter()
            .filter(|manifest| manifest.value.lints.is_none())
            .map(|manifest| {
                Fix::toml(
                    manifest.path.clone(),
                    "add `[lints] workspace = true`".to_owned(),
                    |document| document["lints"]["workspace"] = toml_edit::value(true),
                )
            });
        let relevel = self.lint_levels.iter().filter_map(|lint| {
            let level = lint.fixed()?.to_string();
            let (tool, name) = (lint.tool.clone(), lint.name.clone());
            Some(Fix::toml(
                self.path(ROOT),
                format!("make `{}` `{level}`", lint.lint()),
                move |document| {
                    let item = &mut document["workspace"]["lints"][&tool][&name];
                    if item.is_str() {
                        Fix::set(item, level.as_str());
                    } else {
                        Fix::set(&mut item["level"], level.as_str());
                    }
                },
            ))
        });
        let reprioritize = self
            .lint_levels
            .iter()
            .filter(|lint| lint.misprioritized())
            .map(|lint| {
                let level = lint.fixed().unwrap_or(lint.level);
                let (tool, name) = (lint.tool.clone(), lint.name.clone());
                Fix::toml(
                    self.path(ROOT),
                    format!("give `{}` `priority = -1`", lint.lint()),
                    move |document| {
                        let item = &mut document["workspace"]["lints"][&tool][&name];
                        if item.is_str() {
                            Fix::set(item, level.group());
                        } else {
                            Fix::insert(item, "priority", -1);
                        }
                    },
                )
            });
        let unset = self.unset_lints();
        Checked {
            findings: crates
                .chain(levels)
                .chain(priorities)
                .chain(unset.findings)
                .collect(),
            fixes: inherit
                .chain(relevel)
                .chain(reprioritize)
                .chain(unset.fixes)
                .collect(),
        }
    }

    /// Each lint the standard requires, or turns off in this workspace (see
    /// `TurnedOff`), that `[workspace.lints]` doesn't set, fixed by adding it
    /// under its tool's table, at `warn` or `allow`, a Clippy group as
    /// `{ level, priority = -1 }`. The finding names the setting the fix
    /// writes.
    fn unset_lints(&self) -> Checked {
        let dylint = self
            .root_manifest
            .as_ref()
            .is_some_and(|root| root.value.workspace.loads_dylint());
        let unset: Vec<(&str, &str, toml_edit::Value)> = REQUIRED
            .into_iter()
            .map(|(tool, name)| (tool, name, Level::Warn))
            .chain(
                TURNED_OFF
                    .iter()
                    .filter(|off| dylint || !off.dylint)
                    .map(|off| ("clippy", off.lint, Level::Allow)),
            )
            .filter(|(tool, name, _)| {
                !self
                    .lint_levels
                    .iter()
                    .any(|lint| lint.tool == *tool && lint.name == *name)
            })
            .map(|(tool, name, level)| {
                let setting = if GROUPS.contains(&(tool, name)) {
                    level.group()
                } else {
                    level.to_string().into()
                };
                (tool, name, setting)
            })
            .collect();
        let missing = unset.iter().map(|(tool, name, setting)| Finding {
            path: self.path(ROOT),
            line: 1,
            message: match LintLevel::turned_off(tool, name, dylint) {
                Some(TurnedOff { why, .. }) => format!(
                    "`{tool}::{name}` is unset, but the standard {why}: add `{name} = {setting}` \
                     to `[workspace.lints.{tool}]`"
                ),
                None => format!(
                    "the standard requires `{name} = {setting}` in `[workspace.lints.{tool}]`"
                ),
            },
        });
        let add = unset.iter().map(|(tool, name, setting)| {
            let (tool, name, setting) = (*tool, *name, setting.clone());
            Fix::toml(
                self.path(ROOT),
                format!("add `{name} = {setting}` to `[workspace.lints.{tool}]`"),
                move |document| {
                    let lints = &mut document["workspace"]["lints"];
                    if lints.is_none() {
                        let mut implicit = toml_edit::Table::new();
                        implicit.set_implicit(true);
                        *lints = toml_edit::Item::Table(implicit);
                    }
                    if lints.get(tool).is_none() {
                        lints[tool] = toml_edit::table();
                    }
                    lints[tool][name] = toml_edit::value(setting.clone());
                },
            )
        });
        Checked {
            findings: missing.collect(),
            fixes: add.collect(),
        }
    }
}
