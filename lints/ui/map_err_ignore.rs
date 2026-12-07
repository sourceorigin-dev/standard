//! `map_err_ignore`'s cases: a `map_err(|_| …)` dropping an error that
//! carries something is flagged, a generic one included; one dropping a
//! zero-sized error, such as tokio's `Elapsed`, or naming its error, is not.

use std::num::ParseIntError;

/// Like tokio's `Elapsed`: a private unit field, so it carries nothing.
#[derive(Debug)]
struct Elapsed(());

#[derive(Debug)]
struct Missing;

#[derive(Debug)]
enum Kind {
    Short,
    Long,
}

#[derive(Debug)]
struct Refused(&'static str);

fn parsed(text: &str) -> Result<u8, Refused> {
    text.parse::<u8>().map_err(|_| Refused("not a number"))
}

fn kind(result: Result<u8, Kind>) -> Result<u8, Refused> {
    result.map_err(|_| Refused("which kind is lost"))
}

fn generic<E>(result: Result<u8, E>) -> Result<u8, Refused> {
    result.map_err(|_| Refused("unknown"))
}

fn timed_out(result: Result<u8, Elapsed>) -> Result<u8, Refused> {
    result.map_err(|_| Refused("timed out"))
}

fn unit(result: Result<u8, ()>) -> Result<u8, Refused> {
    result.map_err(|_| Refused("failed"))
}

fn missing(result: Result<u8, Missing>) -> Result<u8, Refused> {
    result.map_err(|_| Refused("missing"))
}

fn named(result: Result<u8, ParseIntError>) -> Result<u8, String> {
    result.map_err(|error| error.to_string())
}

fn main() {
    let _ = (
        parsed,
        kind,
        generic::<Kind>,
        timed_out,
        unit,
        missing,
        named,
    );
    let _ = (Elapsed(()), Kind::Short, Kind::Long);
}

fn borrowed_unit(result: &Result<u8, ()>) -> Result<&u8, u8> {
    result.as_ref().map_err(|_| 0)
}
