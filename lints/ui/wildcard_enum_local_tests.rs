//! `wildcard_enum_local`'s cases in a test build: a catch-all arm in a
//! `#[test]` function or a `#[cfg(test)]` module is not flagged; one in the
//! crate's other code still is.

#[derive(Debug)]
enum Event {
    Start,
    Stop,
    Pause,
}

fn production(event: &Event) -> u8 {
    match event {
        Event::Start => 1,
        _ => 0,
    }
}

#[test]
fn test_function() {
    match Event::Start {
        Event::Start => {}
        event => panic!("unexpected {event:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::Event;

    fn helper(event: &Event) -> u8 {
        match event {
            Event::Start => 1,
            _ => 0,
        }
    }
}

fn main() {}
