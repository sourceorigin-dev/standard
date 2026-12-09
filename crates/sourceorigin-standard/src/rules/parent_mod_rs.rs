//! `parent-mod-rs`: a module with children outside test code is
//! `foo/mod.rs`.

use super::{Finding, Repository};

impl Repository {
    /// Each `foo.rs` beside a `foo/` that holds a file a target reaches
    /// outside test code: its module is `foo/mod.rs`. A `foo.rs` whose only
    /// children are test code, such as the `foo/tests.rs` its
    /// `#[cfg(test)] mod tests;` declares, passes, and so does a target's
    /// root, whose children sit beside it.
    pub(super) fn parent_mod_rs(&self) -> Vec<Finding> {
        self.rust_files()
            .filter(|path| {
                path.file_name().is_some_and(|name| name != "mod.rs")
                    && !self.workspace.metadata.is_crate_root(path)
            })
            .filter_map(|path| {
                let dir = path.with_extension("");
                let child = self.rust_files().find(|other| {
                    other.starts_with(&dir)
                        && !self.workspace.modules.of_file(other).is_empty()
                        && !self.workspace.modules.is_test(other)
                })?;
                Some(Finding {
                    path: path.to_owned(),
                    line: 1,
                    message: format!(
                        "`{}` has a child module outside test code, `{}`: move it to `{}`",
                        path.display(),
                        child.display(),
                        dir.join("mod.rs").display()
                    ),
                })
            })
            .collect()
    }
}
