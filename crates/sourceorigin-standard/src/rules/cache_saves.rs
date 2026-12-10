//! `cache-saves`: caches are saved from `main`, which every branch reads, so
//! a pull request never evicts them with entries no other branch can read,
//! unless an entry's key is content-addressed: then a pull request saves one
//! for each version of what it hashes, which its later pushes restore.

use globset::GlobBuilder;

use super::yaml::Node;
use super::{Finding, Repository};

/// The `save-if` conditions that save from `main` only, or never, as words.
const SAVE_IFS: [&[&str]; 3] = [
    &["false"],
    &["github.ref", "==", "'refs/heads/main'"],
    &["'refs/heads/main'", "==", "github.ref"],
];

/// The events whose caches only their own ref can read.
const SCOPED: [&str; 3] = ["pull_request", "pull_request_target", "merge_group"];

/// The runner's expressions, which no pull request sets.
const RUNNER: [&str; 2] = ["runner.os", "runner.arch"];

/// The commands that print the Rust toolchain's version.
const RUSTC_VERSIONS: [&str; 2] = ["$(rustc --version", "$(rustc -V"];

/// The ways a `run` names the file a step writes its outputs to.
const GITHUB_OUTPUT: [&str; 3] = ["\"$GITHUB_OUTPUT\"", "${GITHUB_OUTPUT}", "$GITHUB_OUTPUT"];

/// An `actions/cache` key, and the steps of its job, whose outputs it may
/// read.
struct CacheKey<'a> {
    key: &'a str,
    steps: &'a [Node],
}

impl CacheKey<'_> {
    /// Its `${{ … }}` expressions, trimmed, or `None` when one doesn't
    /// close.
    fn expressions(&self) -> Option<Vec<&str>> {
        let mut expressions = Vec::new();
        let mut rest = self.key;
        while let Some(start) = rest.find("${{") {
            let (expression, after) = rest[start + 3..].split_once("}}")?;
            expressions.push(expression.trim());
            rest = after;
        }
        Some(expressions)
    }

    /// Whether `expression` is `steps.<id>.outputs.<name>` of a step that
    /// writes only `<name>=$(rustc --version …)` to its outputs, in one
    /// `echo`.
    fn toolchain_version(&self, expression: &str) -> bool {
        let Some((id, name)) = expression
            .strip_prefix("steps.")
            .and_then(|rest| rest.split_once(".outputs."))
        else {
            return false;
        };
        let step = self
            .steps
            .iter()
            .find(|step| step.get("id").and_then(Node::as_str) == Some(id));
        let Some(run) = step.and_then(|step| step.get("run")).and_then(Node::as_str) else {
            return false;
        };
        let run = GITHUB_OUTPUT
            .iter()
            .fold(run.trim().to_owned(), |run, output| run.replace(output, ""));
        let Some(echoed) = run.strip_prefix("echo ") else {
            return false;
        };
        let one_command = !run.contains(['\n', ';', '&', '`']);
        let only_rustc = run.matches('$').count() == 1
            && RUSTC_VERSIONS.iter().any(|version| run.contains(version));
        one_command
            && only_rustc
            && echoed
                .trim_start_matches(['"', '\''])
                .starts_with(&format!("{name}="))
    }

    /// The patterns of `hashFiles('…', …)`, or `None` when `expression` is
    /// another call, or an argument isn't a quoted string.
    fn hashed_patterns(expression: &str) -> Option<Vec<&str>> {
        let mut rest = expression
            .strip_prefix("hashFiles(")?
            .strip_suffix(')')?
            .trim();
        let mut patterns = Vec::new();
        while !rest.is_empty() {
            let (pattern, after) = rest.strip_prefix('\'')?.split_once('\'')?;
            patterns.push(pattern);
            let after = after.trim_start();
            rest = match after.strip_prefix(',') {
                Some(next) => next.trim_start(),
                None if after.is_empty() => after,
                None => return None,
            };
        }
        (!patterns.is_empty()).then_some(patterns)
    }
}

impl Repository {
    /// Each `Swatinem/rust-cache` step whose `save-if` is neither `false`
    /// nor `github.ref == 'refs/heads/main'`, and each `actions/cache` step,
    /// which saves on a miss, in a composite action or a workflow pull
    /// requests or the merge queue run, whose key isn't content-addressed.
    pub(super) fn cache_saves(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        for workflow in &self.workflows {
            let scoped = workflow.is_action()
                || workflow
                    .triggers()
                    .iter()
                    .any(|trigger| SCOPED.contains(trigger));
            for steps in workflow.step_lists() {
                for step in steps {
                    let Some(uses) = step.get("uses") else {
                        continue;
                    };
                    let action = uses.as_str().unwrap_or_default();
                    let message = if action.starts_with("Swatinem/rust-cache@") {
                        (!Self::saves_from_main(step)).then_some(
                            "the Rust cache is saved off `main`: set \
                             `save-if: ${{ github.ref == 'refs/heads/main' }}`",
                        )
                    } else if action.starts_with("actions/cache@") && scoped {
                        let key = step
                            .get("with")
                            .and_then(|with| with.get("key"))
                            .and_then(Node::as_str)
                            .map(|key| CacheKey { key, steps });
                        (!key.is_some_and(|key| self.content_addressed(&key))).then_some(
                            "`actions/cache` saves on a miss, here off `main`: restore with \
                             `actions/cache/restore`, and save with `actions/cache/save` from \
                             `main` only, or build its key only from `hashFiles` of tracked \
                             files, `runner.os`, `runner.arch` and a step's \
                             `echo \"<name>=$(rustc --version)\" >> \"$GITHUB_OUTPUT\"`",
                        )
                    } else {
                        None
                    };
                    findings.extend(message.map(|message| Finding {
                        path: workflow.path.clone(),
                        line: uses.line,
                        message: message.to_owned(),
                    }));
                }
            }
        }
        findings
    }

    /// Whether a `Swatinem/rust-cache` step's `save-if` saves from `main`
    /// only, or never.
    fn saves_from_main(step: &Node) -> bool {
        step.get("with")
            .and_then(|with| with.get("save-if"))
            .and_then(Node::as_str)
            .is_some_and(|condition| {
                let condition = condition
                    .trim()
                    .strip_prefix("${{")
                    .and_then(|inner| inner.strip_suffix("}}"))
                    .unwrap_or(condition);
                let words: Vec<&str> = condition.split_whitespace().collect();
                SAVE_IFS.contains(&words.as_slice())
            })
    }

    /// Whether every expression of `key` is `hashFiles` of patterns that
    /// each match a tracked file (or negate one), the runner's, or a
    /// step's toolchain version, so no ref, run or event changes it.
    fn content_addressed(&self, key: &CacheKey<'_>) -> bool {
        key.expressions().is_some_and(|expressions| {
            expressions.iter().all(|&expression| {
                RUNNER.contains(&expression)
                    || key.toolchain_version(expression)
                    || CacheKey::hashed_patterns(expression).is_some_and(|patterns| {
                        patterns.iter().all(|pattern| self.matches_tracked(pattern))
                    })
            })
        })
    }

    /// Whether `pattern`, a `hashFiles` glob from the repository's root,
    /// is a negation or matches a file git tracks or would track.
    fn matches_tracked(&self, pattern: &str) -> bool {
        if pattern.starts_with('!') {
            return true;
        }
        let pattern = pattern.strip_prefix("./").unwrap_or(pattern);
        GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()
            .is_ok_and(|glob| {
                let glob = glob.compile_matcher();
                self.files.iter().any(|file| glob.is_match(file))
            })
    }
}
