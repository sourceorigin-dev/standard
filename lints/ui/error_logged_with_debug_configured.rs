//! `error_logged_with_debug` with `chain_helper` set: the help names it, and
//! an error formatted through a bare `Display` is flagged too; one wrapped in
//! the helper, and other values, are not; a `Copy` error is flagged too, as it
//! can borrow its source; `#[instrument(err)]`'s event, which no wrapping can
//! change, is not.

use std::fmt;

/// Displays an error with its source chain.
struct ErrorChain<'a>(&'a dyn std::error::Error);

impl fmt::Display for ErrorChain<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)?;
        let mut source = self.0.source();
        while let Some(cause) = source {
            write!(formatter, ": {cause}")?;
            source = cause.source();
        }
        Ok(())
    }
}

/// A `Copy` error with a source.
#[derive(Clone, Copy, Debug)]
struct Failure(&'static std::io::Error);

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("connection failed")
    }
}

impl std::error::Error for Failure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0)
    }
}

fn log(error: &std::io::Error, boxed: Box<dyn std::error::Error + Send + Sync>, failure: Failure) {
    tracing::error!(?error, "read failed");

    tracing::error!(%error, "read failed");
    tracing::warn!(error = %boxed, "plugin failed");
    tracing::error!("read failed: {error}");
    tracing::warn!("plugin failed: {}", boxed);
    tracing::warn!(%failure, "delivery failed");
    tracing::warn!("delivery failed: {failure}");

    tracing::error!(error = %ErrorChain(error), "read failed");
    tracing::error!("read failed: {}", ErrorChain(error));
    let path = "/";
    tracing::info!(%path, "reading {path}");
    println!("not tracing: {error}");
}

#[tracing::instrument(skip_all, err)]
fn connect() -> Result<(), std::io::Error> {
    Err(std::io::Error::other("refused"))
}

fn main() {
    let _ = connect();
}
