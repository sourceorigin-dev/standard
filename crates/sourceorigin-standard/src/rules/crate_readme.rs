//! `crate-readme`: each library's README is its crate documentation.

use std::path::Path;

use super::modules::Modules;
use super::source::Source;
use super::{Finding, Repository};

impl Source {
    /// Whether the file's inner docs include `readme`, from the
    /// repository's root, as `#![doc = include_str!("../README.md")]` does.
    fn includes(&self, readme: &Path) -> bool {
        let dir = self.path.parent().unwrap_or(Path::new(""));
        self.syntax.attrs.iter().any(|attribute| {
            let syn::Meta::NameValue(doc) = &attribute.meta else {
                return false;
            };
            let syn::Expr::Macro(call) = &doc.value else {
                return false;
            };
            doc.path.is_ident("doc")
                && call.mac.path.is_ident("include_str")
                && call
                    .mac
                    .parse_body::<syn::LitStr>()
                    .is_ok_and(|file| Modules::normalize(&dir.join(file.value())) == readme)
        })
    }
}

impl Repository {
    /// Each library crate of the root workspace with no `README.md` beside
    /// its manifest, or whose library root doesn't include it as its docs.
    /// None while `crate-readme` is off.
    pub(super) fn crate_readme(&self) -> Vec<Finding> {
        if !self.config.crate_readme {
            return Vec::new();
        }
        let metadata = &self.workspace.metadata;
        let mut findings = Vec::new();
        for package in &metadata.packages {
            let Some(library) = package.targets.iter().find(|target| target.is_library()) else {
                continue;
            };
            let manifest = metadata.relative(&package.manifest_path);
            let readme = manifest.with_file_name("README.md");
            let root = metadata.relative(&library.src_path);
            let up = root
                .parent()
                .and_then(|dir| dir.strip_prefix(manifest.parent()?).ok())
                .map_or(0, |dir| dir.components().count());
            let include = format!("#![doc = include_str!(\"{}README.md\")]", "../".repeat(up));
            let (path, message) = if self.files.contains(&readme) {
                let included = self
                    .sources
                    .iter()
                    .all(|source| source.path != root || source.includes(&readme));
                if included {
                    continue;
                }
                (
                    root,
                    format!(
                        "make README.md the crate's docs: start the file with `{include}`, \
                         moving any `//!` docs into the README"
                    ),
                )
            } else {
                (
                    manifest,
                    format!(
                        "`{}` has no README.md: write one beside its manifest, saying what the \
                         crate is and how to use it, and make it the crate's docs with \
                         `{include}` atop `{}`",
                        package.name,
                        root.display()
                    ),
                )
            };
            findings.push(Finding {
                path: path.to_owned(),
                line: 1,
                message,
            });
        }
        findings
    }
}
