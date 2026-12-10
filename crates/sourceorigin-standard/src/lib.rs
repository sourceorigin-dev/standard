#![doc = include_str!("../README.md")]

pub mod check_changed;
mod config;
mod file;
mod metadata;
mod noun;
pub mod rules;
mod shell;
#[cfg(test)]
mod testing;
mod workspace;

pub use config::ConfigError;
pub use file::{File, ReadError};
pub use metadata::MetadataError;
pub use workspace::{CommandError, CommandExt, JustDumpError, Workspace};
