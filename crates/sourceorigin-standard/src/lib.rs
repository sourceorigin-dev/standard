#![doc = include_str!("../README.md")]

pub mod check_changed;
mod config;
mod coverage;
mod file;
mod metadata;
mod noun;
pub mod release;
pub mod rules;
mod shell;
#[cfg(test)]
mod testing;
mod vcs;
mod workspace;

pub use config::ConfigError;
pub use coverage::CoverageError;
pub use file::{File, ReadError};
pub use metadata::MetadataError;
pub use workspace::{CommandError, CommandExt, JustDumpError, Workspace};
