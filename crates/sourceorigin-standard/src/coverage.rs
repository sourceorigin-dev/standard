//! The workspace's test coverage per crate, from `cargo llvm-cov`.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt;
use std::ops::AddAssign;
use std::path::PathBuf;

use serde::Deserialize;

use crate::metadata::Metadata;
use crate::workspace::{CommandExt as _, Workspace};
use crate::{CommandError, MetadataError};

/// Why [`Workspace::coverage`] couldn't measure or report the coverage.
#[derive(Debug, thiserror::Error)]
pub enum CoverageError {
    /// `cargo llvm-cov` failed to run, or a test failed.
    #[error(transparent)]
    Command(#[from] CommandError),
    /// `cargo metadata` couldn't name the workspace's crates.
    #[error(transparent)]
    Metadata(#[from] MetadataError),
    /// `cargo llvm-cov report --json` printed something unexpected.
    #[error("parse what `cargo llvm-cov report --json` printed")]
    Parse(#[source] serde_json::Error),
    /// A measured file lies in no workspace crate.
    #[error("{} is in no workspace crate", .0.display())]
    Outside(PathBuf),
}

impl Workspace<'_> {
    /// Runs the workspace's tests with
    /// `cargo llvm-cov nextest --locked --workspace`, `args` following, such
    /// as `--all-features --html` or `--lcov --output-path target/lcov.info`,
    /// then prints a table of each workspace crate's covered lines and
    /// functions, and their total. `args` go to the test run only, not to the
    /// `cargo llvm-cov report` the table reads, so one that picks the build,
    /// such as `--release` or `--target`, breaks the report.
    ///
    /// # Errors
    ///
    /// When a test fails, `cargo llvm-cov` or `cargo metadata` fails, or a
    /// measured file is in no workspace crate.
    pub fn coverage<I>(self, args: I) -> Result<(), CoverageError>
    where
        I: IntoIterator,
        I::Item: AsRef<OsStr>,
    {
        self.command("cargo")
            .args(["llvm-cov", "nextest", "--locked", "--workspace"])
            .args(args)
            .run()?;
        let json = self
            .command("cargo")
            .args(["llvm-cov", "report", "--locked", "--json", "--summary-only"])
            .read()?;
        let export: Export = serde_json::from_str(&json).map_err(CoverageError::Parse)?;
        println!("\n{}", Table::new(&Metadata::load(self)?, &export)?);
        Ok(())
    }
}

/// Each workspace crate's coverage, by name, and the total.
struct Table<'m> {
    crates: BTreeMap<&'m str, Summary>,
    total: Summary,
}

impl<'m> Table<'m> {
    /// The coverage of `export`'s files, summed by the crate of `metadata`
    /// each lies in.
    fn new(metadata: &'m Metadata, export: &Export) -> Result<Self, CoverageError> {
        let mut table = Self {
            crates: BTreeMap::new(),
            total: Summary::default(),
        };
        for file in export.data.iter().flat_map(|data| &data.files) {
            let package = metadata
                .relative(&file.filename)
                .to_str()
                .and_then(|path| metadata.package_of(path))
                .ok_or_else(|| CoverageError::Outside(file.filename.clone()))?;
            *table.crates.entry(&package.name).or_default() += file.summary;
            table.total += file.summary;
        }
        Ok(table)
    }
}

impl fmt::Display for Table<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rows = self.crates.iter().map(|(name, summary)| (*name, summary));
        let rows: Vec<_> = rows.chain([("total", &self.total)]).collect();
        let width = rows
            .iter()
            .map(|(name, _)| name.len())
            .chain(["crate".len()])
            .max()
            .unwrap_or_default();
        writeln!(f, "{:<width$} {:>24} {:>24}", "crate", "lines", "functions")?;
        for (name, summary) in rows {
            writeln!(
                f,
                "{name:<width$} {:>24} {:>24}",
                summary.lines, summary.functions
            )?;
        }
        Ok(())
    }
}

/// `llvm-cov export --summary-only`, as `cargo llvm-cov report --json`
/// prints it.
#[derive(Deserialize)]
struct Export {
    data: Vec<Data>,
}

/// The coverage of one export.
#[derive(Deserialize)]
struct Data {
    files: Vec<File>,
}

/// The coverage of one source file, named by its absolute path.
#[derive(Deserialize)]
struct File {
    filename: PathBuf,
    summary: Summary,
}

/// The lines and functions of some files, and how many of each the tests
/// ran.
#[derive(Clone, Copy, Default, Deserialize)]
struct Summary {
    lines: Count,
    functions: Count,
}

/// How many of `count` lines or functions the tests ran.
#[derive(Clone, Copy, Default, Deserialize)]
struct Count {
    count: u64,
    covered: u64,
}

impl AddAssign for Summary {
    fn add_assign(&mut self, other: Self) {
        self.lines += other.lines;
        self.functions += other.functions;
    }
}

impl AddAssign for Count {
    fn add_assign(&mut self, other: Self) {
        self.count += other.count;
        self.covered += other.covered;
    }
}

/// `covered/count` and the share, to a tenth of a percent rounded down,
/// padded as a whole to the formatter's width.
impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let permille = (self.covered * 1000).checked_div(self.count).unwrap_or(0);
        let percent = format!("{}.{}%", permille / 10, permille % 10);
        f.pad(&format!("{}/{} {percent:>6}", self.covered, self.count))
    }
}

#[cfg(test)]
mod tests {
    use super::Count;

    #[test]
    fn a_count_shows_its_share_to_a_tenth_of_a_percent_rounded_down() {
        for (count, covered, shown) in [
            (0, 0, "0/0   0.0%"),
            (3, 2, "2/3  66.6%"),
            (3, 3, "3/3 100.0%"),
            (2000, 1, "1/2000   0.0%"),
        ] {
            assert_eq!(Count { count, covered }.to_string(), shown);
        }
        let padded = format!(
            "{:>14}",
            Count {
                count: 4,
                covered: 1
            }
        );
        assert_eq!(padded, "    1/4  25.0%");
    }
}
