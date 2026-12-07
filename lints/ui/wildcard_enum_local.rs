//! `wildcard_enum_local`'s cases: a catch-all arm on an enum this crate
//! defines is flagged; one forwarding its binding or valued a constant but
//! `()`, one on a foreign enum, or a match naming every variant, is not.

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

#[derive(Debug)]
enum Event {
    Start,
    Stop,
    Pause,
}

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

impl Columns {
    const NONE: Self = Self { count: 0 };
}

const NOTHING: u8 = 0;

fn constant_assoc(event: &Event) -> Columns {
    match event {
        Event::Start => Columns { count: 1 },
        _ => Columns::NONE,
    }
}

fn constant_item(event: &Event) -> u8 {
    match event {
        Event::Start => 1,
        _ => NOTHING,
    }
}

fn constant_literals(event: &Event) -> (bool, i8, &'static str) {
    match event {
        Event::Start => (true, 1, "start"),
        _ => (false, -1, ""),
    }
}

fn constant_variants(event: &Event) -> Option<Result<(), u8>> {
    match event {
        Event::Start => None,
        Event::Stop => Some(Ok(())),
        _ => Some(Err(0)),
    }
}

fn constant_unit_variant(event: &Event) -> Option<Kind> {
    match event {
        Event::Start => Some(Kind::Tuple(1)),
        _other => Some(Kind::Unit),
    }
}

fn computed(event: &Event) -> Option<Kind> {
    match event {
        Event::Start => None,
        _ => Some(Kind::Tuple(fallback())),
    }
}

fn main() {}

fn ignored(kind: &Kind) {
    match kind {
        Kind::Unit => println!("unit"),
        _ => (),
    }
}
