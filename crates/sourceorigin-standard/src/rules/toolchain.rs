//! `toolchain`: every repository builds with stable Rust, formatted and
//! linted.

use serde::Deserialize;
use toml::Spanned;

use super::Finding;
use super::config_syntax::Unreadable;
use super::fix::{Checked, Fix};
use super::workspaces::CargoWorkspace;

/// The toolchain file, from a workspace's root, which the fix writes.
pub(super) const PATH: &str = "rust-toolchain.toml";

/// The legacy name of the toolchain file, which rustup reads before
/// [`PATH`], in TOML or as a bare channel name.
pub(super) const LEGACY: &str = "rust-toolchain";

/// The channel it pins.
const CHANNEL: &str = "stable";

/// The components it installs, among others.
const COMPONENTS: [&str; 2] = ["rustfmt", "clippy"];

/// `rust-toolchain.toml`.
#[derive(Deserialize)]
pub(super) struct ToolchainFile {
    toolchain: Option<Spanned<Toolchain>>,
}

/// Its `[toolchain]`.
#[derive(Deserialize)]
struct Toolchain {
    channel: Option<Spanned<String>>,
    components: Option<Spanned<Vec<String>>>,
    #[serde(default)]
    targets: Vec<String>,
}

impl ToolchainFile {
    /// The targets it installs besides the host's.
    pub(super) fn targets(&self) -> &[String] {
        self.toolchain
            .as_ref()
            .map_or(&[], |toolchain| &toolchain.get_ref().targets)
    }
}

impl CargoWorkspace {
    /// A toolchain file under the legacy name, alone; else the root's
    /// missing toolchain file, which the fix writes (an unparsable one is
    /// `config-syntax`'s), a channel other than stable, and each required
    /// component it doesn't install. Without a toolchain file of its own,
    /// another workspace builds with the root's.
    pub(super) fn toolchain(&self, unreadable: &Unreadable) -> Checked {
        if self.legacy_toolchain {
            return vec![Finding {
                path: self.path(LEGACY),
                line: 1,
                message: format!(
                    "`{LEGACY}` is the toolchain file's legacy name, which rustup reads before \
                     `{PATH}`: move its pin to `{PATH}`"
                ),
            }]
            .into();
        }
        if self.unreadable(&[PATH], unreadable) {
            return Checked::default();
        }
        let Some(file) = &self.toolchain else {
            if !self.is_root() {
                return Checked::default();
            }
            let path = self.path(PATH);
            return Checked {
                findings: vec![Finding {
                    path: path.clone(),
                    line: 1,
                    message: format!("no {PATH}: pin the `{CHANNEL}` channel there"),
                }],
                fixes: vec![Fix::write(
                    path,
                    format!("pin the `{CHANNEL}` toolchain"),
                    format!(
                        "[toolchain]\nchannel = \"{CHANNEL}\"\ncomponents = [\"{}\"]\n",
                        COMPONENTS.join("\", \"")
                    ),
                )],
            };
        };
        let finding = |line, message| Finding {
            path: file.path.clone(),
            line,
            message,
        };
        let Some(toolchain) = &file.value.toolchain else {
            return vec![finding(
                1,
                format!("no `[toolchain]`: add one with `channel = \"{CHANNEL}\"`"),
            )]
            .into();
        };
        let mut findings = Vec::new();
        let channel = &toolchain.get_ref().channel;
        match channel {
            Some(channel) if channel.get_ref() == CHANNEL => {}
            _ => findings.push(finding(
                channel
                    .as_ref()
                    .map_or_else(|| file.line(toolchain), |channel| file.line(channel)),
                format!(
                    "the toolchain isn't the `{CHANNEL}` channel: set `channel = \"{CHANNEL}\"`, \
                     which rustup keeps current"
                ),
            )),
        }
        let components = toolchain.get_ref().components.as_ref();
        let line = components.map_or_else(|| file.line(toolchain), |list| file.line(list));
        findings.extend(
            COMPONENTS
                .iter()
                .filter(|&&component| {
                    !components.is_some_and(|list| list.get_ref().iter().any(|c| c == component))
                })
                .map(|component| {
                    finding(
                        line,
                        format!("the toolchain lacks the `{component}` component: add it to `components`"),
                    )
                }),
        );
        findings.into()
    }
}
