//! `toolchain`: every repository builds with stable Rust, formatted and
//! linted.

use serde::Deserialize;
use toml::Spanned;

use super::Finding;
use super::config_syntax::Unreadable;
use super::fix::{Checked, Fix};
use super::workspaces::CargoWorkspace;

/// The toolchain files, from a workspace's root, in the order rustup looks
/// for them: the legacy name first.
pub(super) const PATHS: [&str; 2] = ["rust-toolchain", "rust-toolchain.toml"];

/// The one the standard names, which the fix writes.
const PATH: &str = PATHS[1];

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
}

impl CargoWorkspace {
    /// The root's missing toolchain file, which the fix writes (an
    /// unparsable one is `config-syntax`'s), a channel other than stable,
    /// and each required component it doesn't install. Without a toolchain
    /// file of its own, another workspace builds with the root's.
    pub(super) fn toolchain(&self, unreadable: &Unreadable) -> Checked {
        if self.unreadable(&PATHS, unreadable) {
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
