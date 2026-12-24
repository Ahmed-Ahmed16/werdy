//! The adhkar lists as the screen reads them (issue #528): the data, the
//! order with the hundreds in place, and what one visit to a list does.
//! No screen and no clock: the day is handed in.

mod reading;

use std::sync::OnceLock;

use werdy_core::ListDhikr;
use werdy_data::adhkar::{Adhkar, Dhikr, Hundreds, List, Position};

pub use reading::{LAST_TEXT_STEP, Listing, Reading, Said};

/// The adhkar shipped with werdy, read once. Nothing shows without them.
pub fn data() -> Option<&'static Adhkar> {
    static DATA: OnceLock<Option<Adhkar>> = OnceLock::new();
    DATA.get_or_init(|| werdy_data::adhkar::builtin().ok())
        .as_ref()
}

/// Which part of a list a dhikr belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Main,
    Hundreds,
}

/// Which part a key belongs to.
pub fn part_of(hundreds: &Hundreds, key: &str) -> Part {
    if hundreds.items.iter().any(|dhikr| dhikr.key == key) {
        Part::Hundreds
    } else {
        Part::Main
    }
}

/// The dhikr of a list in shown order, with the part each belongs to.
pub fn shown<'a>(hundreds: &'a Hundreds, list: &'a List) -> Vec<(Part, &'a Dhikr)> {
    let main = list.items.iter().map(|dhikr| (Part::Main, dhikr));
    let extra = hundreds.items.iter().map(|dhikr| (Part::Hundreds, dhikr));
    match hundreds.position {
        Position::Start => extra.chain(main).collect(),
        Position::End => main.chain(extra).collect(),
    }
}

/// The list as the reading rules take it.
pub fn in_order(hundreds: &Hundreds, list: &List) -> Vec<ListDhikr> {
    shown(hundreds, list)
        .into_iter()
        .map(|(part, dhikr)| ListDhikr {
            key: dhikr.key.clone(),
            target: dhikr.count,
            required: part == Part::Main || hundreds.required,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dhikr(key: &str, count: u32) -> Dhikr {
        Dhikr {
            key: key.to_owned(),
            text: key.to_owned(),
            count,
            name_only: false,
            full_text: None,
            plain_text: None,
            group: None,
        }
    }

    #[test]
    fn the_hundreds_sit_at_either_end_and_are_needed_only_when_the_data_says() {
        let list = List {
            key: "morning".into(),
            deeds: Vec::new(),
            items: vec![dhikr("a", 1), dhikr("b", 3)],
        };
        for (position, required, expected) in [
            (
                Position::End,
                false,
                [("a", 1, true), ("b", 3, true), ("h", 100, false)],
            ),
            (
                Position::End,
                true,
                [("a", 1, true), ("b", 3, true), ("h", 100, true)],
            ),
            (
                Position::Start,
                false,
                [("h", 100, false), ("a", 1, true), ("b", 3, true)],
            ),
            (
                Position::Start,
                true,
                [("h", 100, true), ("a", 1, true), ("b", 3, true)],
            ),
        ] {
            let hundreds = Hundreds {
                position,
                required,
                items: vec![dhikr("h", 100)],
            };
            let order: Vec<_> = in_order(&hundreds, &list)
                .into_iter()
                .map(|dhikr| (dhikr.key, dhikr.target, dhikr.required))
                .collect();
            let expected: Vec<_> = expected
                .iter()
                .map(|(key, target, required)| ((*key).to_owned(), *target, *required))
                .collect();
            assert_eq!(order, expected, "{position:?} {required}");
        }
    }
}
