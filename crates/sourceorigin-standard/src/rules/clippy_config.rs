//! `clippy-config`: tests may expect, panic and print, but never unwrap, and
//! code locks with `parking_lot`, not `std`.

use super::fix::{Checked, Fix};
use super::settings::Value;
use super::{Finding, Repository};

/// Clippy's configuration, from the repository's root.
pub(super) const PATH: &str = "clippy.toml";

/// The settings it requires.
const REQUIRED: [(&str, Value); 3] = [
    ("allow-expect-in-tests", Value::Bool(true)),
    ("allow-panic-in-tests", Value::Bool(true)),
    ("allow-dbg-in-tests", Value::Bool(true)),
];

/// The setting it may not turn on.
const UNWRAP: &str = "allow-unwrap-in-tests";

/// The setting listing the types Clippy's `disallowed_types` flags.
const DISALLOWED: &str = "disallowed-types";

/// The `std` locks `disallowed-types` must list, each with the lock its
/// `reason` names instead. A `replacement` would make Clippy suggest
/// replacing a whole `use` line or generic type with the bare path.
const LOCKS: [(&str, &str); 2] = [
    ("std::sync::Mutex", "parking_lot::Mutex"),
    ("std::sync::RwLock", "parking_lot::RwLock"),
];

/// How the `reason` of each `disallowed-types` entry the fix adds starts.
const POISONS: &str = "it poisons, so every lock unwraps";

impl Repository {
    /// Each required setting `clippy.toml` lacks or sets otherwise, and each
    /// `std` lock its `disallowed-types` doesn't list, which the fix adds.
    /// Also `allow-unwrap-in-tests` set to anything but `false`, which the
    /// fix removes.
    pub(super) fn clippy_config(&self) -> Checked {
        let Some(clippy) = &self.clippy else {
            return Checked::default();
        };
        let mut checked = clippy.settings_are(&REQUIRED);
        if let Some((line, value)) = clippy.setting(UNWRAP)
            && value.as_bool() != Some(false)
        {
            checked.findings.push(Finding {
                path: PATH.into(),
                line,
                message: format!(
                    "`{UNWRAP}` lets tests unwrap: remove it, and `expect` what should hold"
                ),
            });
            checked
                .fixes
                .push(Fix::toml(PATH, format!("remove `{UNWRAP}`"), |document| {
                    document.remove(UNWRAP);
                }));
        }
        let disallowed = clippy.setting(DISALLOWED);
        for (path, replacement) in LOCKS {
            let listed = disallowed
                .and_then(|(_, types)| types.as_array())
                .is_some_and(|types| {
                    types.iter().any(|listed| {
                        listed
                            .as_str()
                            .or_else(|| listed.get("path").and_then(toml::Value::as_str))
                            == Some(path)
                    })
                });
            if listed {
                continue;
            }
            let reason = format!("{POISONS}: lock with `{replacement}`");
            let entry: toml_edit::InlineTable = [("path", path), ("reason", reason.as_str())]
                .into_iter()
                .collect();
            checked.findings.push(Finding {
                path: PATH.into(),
                line: disallowed.map_or(1, |(line, _)| line),
                message: format!("`{DISALLOWED}` doesn't list `{path}`: add `{entry}` to it"),
            });
            checked.fixes.push(Fix::toml(
                PATH,
                format!("forbid `{path}`"),
                move |document| {
                    let types = document
                        .entry(DISALLOWED)
                        .or_insert_with(|| toml_edit::value(toml_edit::Array::new()));
                    if let Some(tables) = types.as_array_of_tables_mut() {
                        tables.push(entry.clone().into_table());
                    } else if let Some(types) = types.as_array_mut() {
                        let trailing = types.trailing().as_str().unwrap_or_default();
                        let prefix = if trailing.contains('\n') {
                            format!("{trailing}    ")
                        } else {
                            "\n    ".to_owned()
                        };
                        types.push_formatted(
                            toml_edit::Value::from(entry.clone()).decorated(prefix, ""),
                        );
                        types.set_trailing_comma(true);
                        types.set_trailing("\n");
                    }
                },
            ));
        }
        checked
    }
}
