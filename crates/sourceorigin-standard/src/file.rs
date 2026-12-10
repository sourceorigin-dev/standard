//! Reading a file whole.

use std::path::{Path, PathBuf};

/// The file at a path, to read whole: [`File::bytes`] and [`File::text`]
/// give `None` when there is none, and [`File::required_text`] an error.
#[derive(Debug, Clone, Copy)]
pub struct File<'a>(pub &'a Path);

/// Why a file couldn't be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// It exists but couldn't be read.
    #[error("read {}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why it couldn't be read.
        #[source]
        source: std::io::Error,
    },
    /// It must exist, and there is none.
    #[error("read {}: there is no such file", path.display())]
    Missing {
        /// The file.
        path: PathBuf,
    },
    /// It isn't UTF-8 text.
    #[error("read {}: line {line} isn't UTF-8 text", path.display())]
    NotText {
        /// The file.
        path: PathBuf,
        /// The line, from 1, where it stops being UTF-8.
        line: usize,
        /// Where its bytes stop being UTF-8.
        #[source]
        source: std::string::FromUtf8Error,
    },
}

impl File<'_> {
    /// Its bytes, or `None` when there is no file.
    ///
    /// # Errors
    ///
    /// [`ReadError::Io`] when it exists but can't be read.
    #[expect(
        clippy::disallowed_methods,
        reason = "the one read every other goes through"
    )]
    pub fn bytes(self) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(ReadError::Io {
                path: self.0.to_owned(),
                source,
            }),
        }
    }

    /// Its text, or `None` when there is no file.
    ///
    /// # Errors
    ///
    /// [`ReadError::Io`] when it exists but can't be read, and
    /// [`ReadError::NotText`] when it isn't UTF-8.
    pub fn text(self) -> Result<Option<String>, ReadError> {
        let Some(bytes) = self.bytes()? else {
            return Ok(None);
        };
        String::from_utf8(bytes).map(Some).map_err(|source| {
            let valid = &source.as_bytes()[..source.utf8_error().valid_up_to()];
            ReadError::NotText {
                path: self.0.to_owned(),
                line: std::str::from_utf8(valid).map_or(1, |valid| valid.split('\n').count()),
                source,
            }
        })
    }

    /// Its text, from a file that must exist.
    ///
    /// # Errors
    ///
    /// [`ReadError::Missing`] when there is no file, and those of
    /// [`File::text`].
    pub fn required_text(self) -> Result<String, ReadError> {
        self.text()?.ok_or_else(|| ReadError::Missing {
            path: self.0.to_owned(),
        })
    }
}
