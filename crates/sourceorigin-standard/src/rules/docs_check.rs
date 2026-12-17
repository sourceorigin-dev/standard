//! `docs-check`: CI builds the book without a warning and checks every
//! link of the documentation, through `cargo xtask standard docs`.

use std::path::Path;
use std::process::ExitCode;

use toml_edit::Item;

use super::docs_summary::{BOOK, SRC};
use super::manifest::ROOT;
use super::modules::Modules;
use super::{Error, Finding, Repository};
use crate::ReadError;
use crate::workspace::Workspace;

/// The recipe that checks the documentation, and the form of `cargo xtask
/// standard` it runs.
const DOCS: &str = "docs";

/// Where mdBook builds the book when `book.toml` sets no `build-dir`.
const BUILD_DIR: &str = "book";

/// Where a link to the repository that doesn't point at `main` resolves, so
/// that lychee reports it.
const OFF_MAIN: &str = "file:///links-to-this-repository-must-point-at-main/";

/// A repository on GitHub, as `[workspace.package]`'s `repository` names
/// it: `https://github.com/<owner>/<name>`.
#[derive(Debug, PartialEq, Eq)]
struct GitHub<'a> {
    owner: &'a str,
    name: &'a str,
}

impl<'a> GitHub<'a> {
    /// The repository `url` names, with or without a trailing `/` or
    /// `.git`; `None` for any other URL.
    fn parse(url: &'a str) -> Option<Self> {
        let path = url
            .strip_prefix("https://github.com/")?
            .trim_end_matches('/');
        let (owner, name) = path.strip_suffix(".git").unwrap_or(path).split_once('/')?;
        let part = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        (part(owner) && part(name)).then_some(Self { owner, name })
    }

    /// The regular expression lychee's `--remap` matches a link to one of
    /// its files with, up to the branch or commit: a page or directory on
    /// GitHub, or a raw file.
    fn pattern(&self) -> String {
        let repository = format!("{}/{}", self.owner, self.name).replace('.', "\\.");
        format!(
            "https://(github\\.com/{repository}/(blob|tree)|raw\\.githubusercontent\\.com/\
             {repository})"
        )
    }
}

impl Repository {
    /// With a `book.toml`: where `just docs` or CI don't run `cargo xtask
    /// standard docs`, as [`Repository::runs_standard`] finds, and no
    /// GitHub `repository` in `[workspace.package]` for it to read.
    pub(super) fn docs_check(&self) -> Vec<Finding> {
        if self.book.is_none() {
            return Vec::new();
        }
        let mut findings = self.runs_standard(
            DOCS,
            DOCS,
            "builds the book and checks the documentation's links",
        );
        let repository = self
            .workspace
            .root_manifest
            .as_ref()
            .and_then(|manifest| manifest.value.workspace.package.as_ref())
            .and_then(|package| package.get_ref().repository.as_ref());
        if self.workspace.root_manifest.is_some()
            && repository
                .and_then(|url| GitHub::parse(url.get_ref()))
                .is_none()
        {
            findings.push(Finding {
                path: ROOT.into(),
                line: 1,
                message: "`[workspace.package]` names no GitHub `repository`, which `cargo xtask \
                          standard docs` keeps links to on `main`: set `repository = \
                          \"https://github.com/<owner>/<name>\"`"
                    .to_owned(),
            });
        }
        findings
    }
}

impl Workspace<'_> {
    /// Builds the book with `mdbook build`, failing on any warning, then
    /// checks the links of every Markdown file but the book's `SUMMARY.md`,
    /// which mdBook checks, and of the built book, offline with lychee,
    /// which reads `lychee.toml`. A link to the repository's GitHub on
    /// `main` resolves to the checkout, and one on another branch or commit
    /// fails. Prints why and returns [`ExitCode::FAILURE`] without a book
    /// or a GitHub `repository`, or when a step fails.
    pub(super) fn check_docs(self) -> Result<ExitCode, Error> {
        let Some(book) = self.toml(BOOK)? else {
            eprintln!("no `{BOOK}` to build");
            return Ok(ExitCode::FAILURE);
        };
        let manifest = self.toml(ROOT)?;
        let Some(github) = manifest
            .as_ref()
            .and_then(|manifest| manifest.get("workspace")?.get("package")?.get("repository"))
            .and_then(Item::as_str)
            .and_then(GitHub::parse)
        else {
            eprintln!(
                "`{ROOT}`'s `[workspace.package]` names no `repository = \
                 \"https://github.com/<owner>/<name>\"` to keep links on `main`"
            );
            return Ok(ExitCode::FAILURE);
        };
        let (built, log) = self.transcript("mdbook", &["build"])?;
        if !built || log.contains("WARN") {
            eprint!("{log}");
            return Ok(ExitCode::FAILURE);
        }
        let root = self.root().canonicalize().map_err(|source| ReadError::Io {
            path: self.root().to_owned(),
            source,
        })?;
        let setting = |table: &str, key: &str, default| {
            book.get(table)
                .and_then(|table| table.get(key))
                .and_then(Item::as_str)
                .unwrap_or(default)
        };
        let summary =
            Modules::normalize(&Path::new(setting("book", "src", SRC)).join("SUMMARY.md"));
        let files = self.inventory("**/*.md")?;
        let built = root.join(setting("build", "build-dir", BUILD_DIR));
        let built = built.display().to_string();
        let pattern = github.pattern();
        let main = format!("{pattern}/main/ file://{}/", root.display());
        let elsewhere = format!("{pattern}/ {OFF_MAIN}");
        let mut args = vec![
            "--offline",
            "--root-dir",
            &built,
            "--remap",
            &main,
            "--remap",
            &elsewhere,
        ];
        args.extend(
            files
                .paths
                .iter()
                .filter(|path| Path::new(path) != summary)
                .map(String::as_str),
        );
        args.push(&built);
        Ok(if self.status("lychee", &args, &[])? {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }
}

#[cfg(test)]
mod tests {
    use super::GitHub;

    #[test]
    fn a_github_url_gives_the_pattern_of_its_links() {
        for url in [
            "https://github.com/sourceorigin-dev/piqueld",
            "https://github.com/sourceorigin-dev/piqueld/",
            "https://github.com/sourceorigin-dev/piqueld.git",
        ] {
            assert_eq!(
                GitHub::parse(url).map(|github| github.pattern()).as_deref(),
                Some(
                    "https://(github\\.com/sourceorigin-dev/piqueld/(blob|tree)|\
                     raw\\.githubusercontent\\.com/sourceorigin-dev/piqueld)"
                ),
                "{url}"
            );
        }
        assert_eq!(
            GitHub::parse("https://github.com/a/b.rs").map(|github| github.pattern()),
            Some(
                "https://(github\\.com/a/b\\.rs/(blob|tree)|raw\\.githubusercontent\\.com/a/b\\.rs)"
                    .to_owned()
            )
        );
        for url in [
            "https://gitlab.com/a/b",
            "https://github.com/a",
            "https://github.com/a/b/c",
            "http://github.com/a/b",
        ] {
            assert_eq!(GitHub::parse(url), None, "{url}");
        }
    }
}
