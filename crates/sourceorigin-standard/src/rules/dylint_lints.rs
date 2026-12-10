//! `dylint-lints`: the repository loads the standard's Dylint lints, and CI
//! runs them.

use std::path::{Path, PathBuf};

use toml_edit::{Array, InlineTable, Value};

use super::fix::{Checked, Fix};
use super::manifest::{Dylint, ROOT, Setting};
use super::workflows::Workflow;
use super::yaml::Node;
use super::{Finding, Repository};

/// The repository the library lives in.
const GIT: &str = "https://github.com/sourceorigin-dev/standard";

/// The directory of it that holds the library.
const PATTERN: &str = "lints";

/// The cfg the lints' exceptions use, which `check-cfg` declares.
const CHECK_CFG: &str = "cfg(dylint_lib, values(any()))";

/// The workflow whose jobs the `ci` check sums up.
const CI: &str = ".github/workflows/ci.yml";

/// The tool that runs the lints, which CI installs.
const TOOL: &str = "cargo-dylint";

impl Dylint {
    /// Whether one of its libraries is the standard's: from `GIT`, with or
    /// without a `.git` suffix or a trailing `/`, at a commit hash (`rev`)
    /// or a tag (`tag`), with `pattern = "lints"`.
    fn loads_standard(&self) -> bool {
        self.libraries.iter().any(|library| {
            let field = |key| library.get(key).and_then(toml::Value::as_str);
            let git = field("git").map(|git| {
                let git = git.trim_end_matches('/');
                git.strip_suffix(".git").unwrap_or(git)
            });
            let commit = field("rev").is_some_and(|rev| {
                (7..=40).contains(&rev.len()) && rev.chars().all(|c| c.is_ascii_hexdigit())
            });
            git == Some(GIT)
                && (commit || field("tag").is_some_and(|tag| !tag.is_empty()))
                && field("pattern") == Some(PATTERN)
        })
    }
}

impl Repository {
    /// A root manifest that doesn't load the library from this repository's
    /// git at a commit or tag, or doesn't declare the `dylint_lib` cfg,
    /// which `--fix` declares; no recipe running `cargo dylint`; and a
    /// `ci.yml` that doesn't install `cargo-dylint`. A file that doesn't
    /// parse is `config-syntax`'s.
    pub(super) fn dylint_lints(&self) -> Checked {
        let mut checked = self.dylint_manifest();
        let recipe = self.justfiles.iter().any(|justfile| {
            justfile.recipe_commands().iter().any(|command| {
                command
                    .cargo()
                    .and_then(<[_]>::first)
                    .is_some_and(|subcommand| subcommand.is("dylint"))
            })
        });
        if !recipe {
            checked.findings.push(Finding {
                path: PathBuf::from(crate::workspace::JUSTFILE),
                line: 1,
                message: "no recipe runs the Dylint lints: run `DYLINT_RUSTFLAGS='-D warnings' \
                          cargo dylint --all -- --locked --all-targets` in one, such as `lint`"
                    .to_owned(),
            });
        }
        let installs = self
            .workflows
            .iter()
            .filter(|workflow| workflow.path == Path::new(CI))
            .flat_map(Workflow::steps)
            .any(|step| {
                let with = step.get("with").map_or_default(Node::entries);
                with.iter()
                    .map(|(_, value)| value)
                    .chain(step.get("run"))
                    .filter_map(Node::as_str)
                    .any(|text| text.contains(TOOL))
            });
        if !installs && !self.unreadable.contains(CI) {
            checked.findings.push(Finding {
                path: CI.into(),
                line: 1,
                message: format!(
                    "no job installs `{TOOL}`, so none runs the Dylint lints: install it and \
                     `dylint-link` in the job that runs the recipe running them"
                ),
            });
        }
        checked
    }

    /// The root manifest's findings: a library that isn't the standard's,
    /// and an `unexpected_cfgs` that doesn't declare `CHECK_CFG`, with the
    /// fix declaring it.
    fn dylint_manifest(&self) -> Checked {
        let mut checked = Checked::default();
        let Some(root) = &self.workspace.root_manifest else {
            return checked;
        };
        let workspace = &root.value.workspace;
        let dylint = workspace.metadata.dylint.as_ref();
        if !dylint.is_some_and(|dylint| dylint.get_ref().loads_standard()) {
            checked.findings.push(Finding {
                path: ROOT.into(),
                line: dylint.map_or(1, |dylint| root.line(dylint)),
                message: format!(
                    "the workspace doesn't load the standard's Dylint lints: add `{{ git = \
                     \"{GIT}\", rev = \"<commit hash>\", pattern = \"{PATTERN}\" }}`, or `tag = \
                     \"<tag>\"` in place of `rev`, to `libraries` under \
                     `[workspace.metadata.dylint]`"
                ),
            });
        }
        let compact = |cfg: &str| cfg.split_whitespace().collect::<String>();
        let rust = workspace.lints.get("rust");
        let unexpected = rust.and_then(|lints| {
            lints
                .get_ref()
                .iter()
                .find(|(name, _)| name.get_ref() == "unexpected_cfgs")
        });
        let (line, message) = match unexpected {
            Some((_, setting))
                if setting
                    .check_cfg()
                    .iter()
                    .any(|cfg| compact(cfg) == compact(CHECK_CFG)) =>
            {
                return checked;
            }
            Some((name, Setting::Level(level))) => (
                root.line(name),
                format!(
                    "`unexpected_cfgs` doesn't declare the cfg the Dylint lints' exceptions use: \
                     make it `{{ level = \"{level}\", check-cfg = [\"{CHECK_CFG}\"] }}`"
                ),
            ),
            Some((name, Setting::Table { check_cfg, .. })) if check_cfg.is_empty() => (
                root.line(name),
                format!(
                    "`unexpected_cfgs` doesn't declare the cfg the Dylint lints' exceptions use: \
                     add `check-cfg = [\"{CHECK_CFG}\"]` to it"
                ),
            ),
            Some((name, Setting::Table { .. })) => (
                root.line(name),
                format!(
                    "`unexpected_cfgs` doesn't declare the cfg the Dylint lints' exceptions use: \
                     add `\"{CHECK_CFG}\"` to its `check-cfg` list"
                ),
            ),
            None => (
                rust.map_or(1, |rust| root.line(rust)),
                format!(
                    "`[workspace.lints.rust]` doesn't set `unexpected_cfgs`, so nothing declares \
                     the cfg the Dylint lints' exceptions use: add `unexpected_cfgs = {{ level = \
                     \"warn\", check-cfg = [\"{CHECK_CFG}\"] }}`"
                ),
            ),
        };
        checked.findings.push(Finding {
            path: ROOT.into(),
            line,
            message,
        });
        checked.fixes.push(Fix::toml(
            ROOT,
            format!("add `{CHECK_CFG}` to `unexpected_cfgs`'s `check-cfg`"),
            |document| {
                let entry = &mut Fix::lints(document, "rust")["unexpected_cfgs"];
                if !entry.is_table_like() {
                    let mut table = InlineTable::new();
                    table.insert("level", entry.as_str().unwrap_or("warn").into());
                    if entry.is_none() {
                        *entry = toml_edit::value(table);
                    } else {
                        Fix::set(entry, table);
                    }
                }
                let cfgs = entry.as_table_like_mut().map(|table| {
                    table
                        .entry("check-cfg")
                        .or_insert(toml_edit::value(Array::new()))
                });
                if let Some(cfgs) = cfgs.and_then(toml_edit::Item::as_array_mut) {
                    let mut cfg = Value::from(CHECK_CFG);
                    match cfgs.iter().last() {
                        Some(last)
                            if last.decor().prefix().is_some_and(|prefix| {
                                prefix.as_str().is_some_and(|prefix| prefix.contains('\n'))
                            }) =>
                        {
                            *cfg.decor_mut() = last.decor().clone();
                            cfgs.push_formatted(cfg);
                        }
                        _ => cfgs.push(cfg),
                    }
                }
                if let Some(inline) = entry.as_inline_table_mut() {
                    inline.fmt();
                }
            },
        ));
        checked
    }
}
