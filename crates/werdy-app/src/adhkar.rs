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

/// Which part of a list a dhikr belongs to: one of the list's groups, by its
/// place among them, or the hundreds. Each part has its own tab.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Group(usize),
    Hundreds,
}

/// The groups of a list, in shown order.
pub fn groups(list: &List) -> Vec<&str> {
    let mut groups: Vec<&str> = Vec::new();
    for group in list.items.iter().filter_map(|dhikr| dhikr.group.as_deref()) {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    groups
}

/// The part of one list dhikr, by its group's place among the list's groups.
fn group_part(list: &List, dhikr: &Dhikr) -> Part {
    let groups = groups(list);
    let at = dhikr
        .group
        .as_deref()
        .and_then(|group| groups.iter().position(|known| *known == group))
        .unwrap_or_default();
    Part::Group(at)
}

/// Which part a key belongs to.
pub fn part_of(hundreds: &Hundreds, list: &List, key: &str) -> Part {
    if hundreds.items.iter().any(|dhikr| dhikr.key == key) {
        return Part::Hundreds;
    }
    list.items
        .iter()
        .find(|dhikr| dhikr.key == key)
        .map_or(Part::Group(0), |dhikr| group_part(list, dhikr))
}

/// Every part of a list in shown order: its groups, and the hundreds at
/// their end.
pub fn parts(hundreds: &Hundreds, list: &List) -> Vec<Part> {
    let groups = (0..groups(list).len().max(1)).map(Part::Group);
    match hundreds.position {
        Position::Start => std::iter::once(Part::Hundreds).chain(groups).collect(),
        Position::End => groups.chain(std::iter::once(Part::Hundreds)).collect(),
    }
}

/// The dhikr of a list in shown order, with the part each belongs to.
pub fn shown<'a>(hundreds: &'a Hundreds, list: &'a List) -> Vec<(Part, &'a Dhikr)> {
    let main = list
        .items
        .iter()
        .map(|dhikr| (group_part(list, dhikr), dhikr));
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
            required: part != Part::Hundreds || hundreds.required,
            open: part == Part::Hundreds,
        })
        .collect()
}

/// The dhikr just after `key` in the list, or just before it, read or not.
/// Nothing past either end.
pub fn neighbour<'a>(order: &'a [ListDhikr], key: &str, forward: bool) -> Option<&'a str> {
    let at = order.iter().position(|dhikr| dhikr.key == key)?;
    let to = if forward {
        at.checked_add(1)?
    } else {
        at.checked_sub(1)?
    };
    order.get(to).map(|dhikr| dhikr.key.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swipe_moves_to_the_dhikr_next_to_it_and_stops_at_either_end() {
        let line = |key: &str| ListDhikr {
            key: key.to_owned(),
            target: 1,
            required: true,
            open: false,
        };
        let order = [line("a"), line("b"), line("c")];
        assert_eq!(neighbour(&order, "b", true), Some("c"));
        assert_eq!(neighbour(&order, "b", false), Some("a"));
        assert_eq!(neighbour(&order, "c", true), None);
        assert_eq!(neighbour(&order, "a", false), None);
        assert_eq!(neighbour(&order, "gone", true), None);
    }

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
    fn each_group_is_a_part_and_the_hundreds_are_the_last_one() {
        let grouped = |key: &str, group: &str| Dhikr {
            group: Some(group.to_owned()),
            ..dhikr(key, 1)
        };
        let list = List {
            key: "morning".into(),
            deeds: Vec::new(),
            items: vec![grouped("a", "x"), grouped("b", "x"), grouped("c", "y")],
        };
        let hundreds = Hundreds {
            position: Position::End,
            required: false,
            items: vec![dhikr("h", 100)],
        };
        assert_eq!(groups(&list), ["x", "y"]);
        assert_eq!(
            parts(&hundreds, &list),
            [Part::Group(0), Part::Group(1), Part::Hundreds]
        );
        assert_eq!(part_of(&hundreds, &list, "b"), Part::Group(0));
        assert_eq!(part_of(&hundreds, &list, "c"), Part::Group(1));
        assert_eq!(part_of(&hundreds, &list, "h"), Part::Hundreds);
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
