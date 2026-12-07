//! `wildcard_enum_local`'s cases, with `dylint.toml` listing `Kind`,
//! `events::Event`, a struct, and a missing enum of this crate and of
//! another: a catch-all arm on a listed enum is flagged, a constant one too;
//! one forwarding its binding, one on an enum it doesn't list, or a match
//! naming every variant, is not. The struct and this crate's missing enum
//! are flagged at the crate's root; the other crate's entry is not.

use std::io::ErrorKind;

enum Kind {
    Unit,
    Tuple(u8),
    Struct { value: u8 },
}

fn fallback() -> u8 {
    1
}

fn wildcard(kind: &Kind) -> u8 {
    match kind {
        Kind::Unit => 0,
        _ => fallback(),
    }
}

fn unused_binding(kind: Kind) -> u8 {
    match kind {
        Kind::Tuple(value) => value,
        _other => fallback(),
    }
}

fn unused_bound_wildcard(kind: Kind) -> u8 {
    match kind {
        Kind::Unit => 0,
        _other @ _ => fallback(),
    }
}

fn used_binding(kind: Kind) -> u8 {
    match kind {
        Kind::Tuple(value) => value,
        other => wildcard(&other),
    }
}

fn used_bound_wildcard(kind: &Kind) -> u8 {
    match kind {
        Kind::Unit => 0,
        other @ _ => wildcard(other),
    }
}

fn partly_covered(kind: &Kind) -> u8 {
    match kind {
        Kind::Tuple(1) => 1,
        Kind::Struct { .. } => 2,
        _ => fallback(),
    }
}

fn every_variant(kind: &Kind) -> u8 {
    match kind {
        Kind::Unit | Kind::Tuple(_) => 0,
        Kind::Struct { value } => *value,
    }
}

fn guarded(kind: &Kind, flag: bool) -> u8 {
    match kind {
        Kind::Unit => 0,
        _ if flag => 1,
        Kind::Tuple(_) | Kind::Struct { .. } => 2,
    }
}

fn only_catch_all(kind: &Kind) -> u8 {
    match kind {
        _ => 0,
    }
}

fn foreign(kind: ErrorKind) -> u8 {
    match kind {
        ErrorKind::NotFound => 0,
        _ => 1,
    }
}

fn option(kind: Option<Kind>) -> u8 {
    match kind {
        Some(Kind::Unit) => 0,
        _ => 1,
    }
}

fn from_macro(kind: &Kind) -> bool {
    matches!(kind, Kind::Unit)
}

#[expect(wildcard_enum_local, reason = "the case an exception covers")]
fn expected(kind: &Kind) -> u8 {
    match kind {
        Kind::Unit => 0,
        _ => fallback(),
    }
}

fn forwards_nested_binding(kind: &Kind) -> u8 {
    match kind {
        Kind::Unit => 0,
        _outer @ other @ _ => wildcard(other),
    }
}

mod events {
    #[derive(Debug)]
    pub enum Event {
        Start,
        Stop,
        Pause,
    }
}

use events::Event;

fn logged_binding(event: Event) -> u8 {
    match event {
        Event::Start => 1,
        other => {
            eprintln!("ignored {other:?}");
            0
        }
    }
}

fn unreachable_binding(event: Event) -> u8 {
    match event {
        Event::Start => 1,
        other => unreachable!("{other:?}"),
    }
}

fn discarded_binding(event: Event) -> u8 {
    match event {
        Event::Start => 1,
        other => {
            let _ = &other;
            0
        }
    }
}

fn named_discard(event: Event) -> u8 {
    match event {
        Event::Start => 1,
        other => {
            let _unused = other;
            0
        }
    }
}

struct Columns {
    count: u8,
}

fn constant(event: &Event) -> bool {
    match event {
        Event::Start => true,
        _ => false,
    }
}

fn computed(event: &Event) -> Option<Kind> {
    match event {
        Event::Start => None,
        _ => Some(Kind::Tuple(fallback())),
    }
}

enum Unlisted {
    One,
    Two,
}

fn unlisted(value: &Unlisted) -> Columns {
    match value {
        Unlisted::One => Columns { count: 1 },
        _ => Columns { count: 0 },
    }
}

fn main() {}

fn ignored(kind: &Kind) {
    match kind {
        Kind::Unit => println!("unit"),
        _ => (),
    }
}
