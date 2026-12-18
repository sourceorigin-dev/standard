//! Reading a file whole.

use std::path::{Path, PathBuf};

/// The file at a path, to read whole, as [`File::required_text`] reads it.
#[derive(Debug, Clone, Copy)]
pub struct File<'a>(pub &'a Path);

/// Why a file couldn't be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// It couldn't be read, as when there is none.
    #[error("read {}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why it couldn't be read.
        #[source]
        source: std::io::Error,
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
    /// Returns the file type without following a final symlink, or `None`
    /// if the path is missing. Other metadata errors propagate.
    pub(crate) fn kind(self) -> Result<Option<std::fs::FileType>, ReadError> {
        match self.0.symlink_metadata() {
            Ok(metadata) => Ok(Some(metadata.file_type())),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(ReadError::Io {
                path: self.0.to_owned(),
                source,
            }),
        }
    }

    /// Its bytes.
    #[expect(
        clippy::disallowed_methods,
        reason = "the one read every other goes through"
    )]
    fn read(self) -> Result<Vec<u8>, ReadError> {
        std::fs::read(self.0).map_err(|source| ReadError::Io {
            path: self.0.to_owned(),
            source,
        })
    }

    /// Its bytes, or `None` when there is no file. Errors as
    /// [`File::required_text`] does, but for a missing file.
    pub(crate) fn bytes(self) -> Result<Option<Vec<u8>>, ReadError> {
        match self.read() {
            Err(ReadError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                Ok(None)
            }
            read => read.map(Some),
        }
    }

    /// Its text, or `None` when there is no file. Errors as
    /// [`File::required_text`] does, but for a missing file.
    pub(crate) fn text(self) -> Result<Option<String>, ReadError> {
        self.bytes()?.map(|bytes| self.utf8(bytes)).transpose()
    }

    /// Its text, from a file that must exist.
    ///
    /// # Errors
    ///
    /// [`ReadError::Io`] when it can't be read, as when there is none, and
    /// [`ReadError::NotText`] when it isn't UTF-8.
    pub fn required_text(self) -> Result<String, ReadError> {
        self.utf8(self.read()?)
    }

    /// `bytes` as text, or [`ReadError::NotText`] naming the line where they
    /// stop being UTF-8.
    fn utf8(self, bytes: Vec<u8>) -> Result<String, ReadError> {
        String::from_utf8(bytes).map_err(|source| {
            let valid = &source.as_bytes()[..source.utf8_error().valid_up_to()];
            ReadError::NotText {
                path: self.0.to_owned(),
                line: valid.split(|&byte| byte == b'\n').count(),
                source,
            }
        })
    }
}
