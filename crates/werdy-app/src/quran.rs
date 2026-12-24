//! The Quran data and the small rules of its page (issue #530).

use std::sync::OnceLock;

use dioxus::prelude::Key;
use werdy_core::without_tashkil;
use werdy_data::quran::{Quran, Surah};

/// The mushaf and the page's choices, read once. Nothing shows without them.
pub fn data() -> Option<&'static Quran> {
    static DATA: OnceLock<Option<Quran>> = OnceLock::new();
    DATA.get_or_init(|| werdy_data::quran::builtin().ok())
        .as_ref()
}

/// Whether a surah's Arabic or Latin name holds what was typed. Hamza,
/// tashkil and the hyphens and spaces of the Latin names do not count.
pub fn names_surah(surah: &Surah, query: &str) -> bool {
    let query = folded(query);
    [&surah.name_ar, &surah.name_en]
        .iter()
        .any(|name| folded(name).contains(&query))
}

/// A name as it is compared.
fn folded(name: &str) -> String {
    without_tashkil(name)
        .chars()
        .filter(|&ch| !ch.is_whitespace() && !matches!(ch, '-' | '\''))
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ة' => 'ه',
            'ى' | 'ئ' => 'ي',
            'ؤ' => 'و',
            other => other,
        })
        .collect()
}

/// A move inside a grid of cells.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Back,
    Forward,
    Up,
    Down,
    First,
    Last,
}

/// The move a key makes, or `None` for a key the grid leaves alone.
pub fn step_for(key: &Key, right_to_left: bool) -> Option<Step> {
    let (left, right) = if right_to_left {
        (Step::Forward, Step::Back)
    } else {
        (Step::Back, Step::Forward)
    };
    match key {
        Key::ArrowLeft => Some(left),
        Key::ArrowRight => Some(right),
        Key::ArrowUp => Some(Step::Up),
        Key::ArrowDown => Some(Step::Down),
        Key::Home => Some(Step::First),
        Key::End => Some(Step::Last),
        _ => None,
    }
}

/// The cell reached from cell `at` of `count`, in rows of `columns`. A move
/// past an edge stays, except that a move down to a shorter last row takes
/// its last cell.
pub fn grid_step(at: usize, count: usize, columns: usize, step: Step) -> usize {
    let columns = columns.max(1);
    let last = count.saturating_sub(1);
    match step {
        Step::Back => at.saturating_sub(1),
        Step::Forward => (at + 1).min(last),
        Step::Up => at.checked_sub(columns).unwrap_or(at),
        Step::Down if at / columns < last / columns => (at + columns).min(last),
        Step::Down => at,
        Step::First => 0,
        Step::Last => last,
    }
}

#[cfg(test)]
mod tests {
    use dioxus::prelude::Key;

    use super::{Step, data, grid_step, names_surah, step_for};

    #[allow(clippy::expect_used)]
    fn surah(number: usize) -> &'static werdy_data::quran::Surah {
        &data().expect("Quran data").surahs[number - 1]
    }

    #[test]
    fn a_surah_is_found_however_its_name_is_typed() {
        for (number, query) in [
            (3, "عمران"),
            (3, "ال عمران"),
            (17, "الاسراء"),
            (34, "سبا"),
            (2, "البَقَرَة"),
            (2, "البقره"),
            (2, "baqara"),
            (2, "Al Baqara"),
            (6, "alanaam"),
            (2, "  "),
        ] {
            assert!(names_surah(surah(number), query), "{number}: {query}");
        }
        for query in ["مريم", "maryam", "zz"] {
            assert!(!names_surah(surah(2), query), "{query}");
        }
    }

    #[test]
    fn arrow_keys_move_as_the_page_reads() {
        for (right_to_left, left, right) in [
            (false, Step::Back, Step::Forward),
            (true, Step::Forward, Step::Back),
        ] {
            assert_eq!(step_for(&Key::ArrowLeft, right_to_left), Some(left));
            assert_eq!(step_for(&Key::ArrowRight, right_to_left), Some(right));
        }
        assert_eq!(step_for(&Key::ArrowUp, true), Some(Step::Up));
        assert_eq!(step_for(&Key::ArrowDown, true), Some(Step::Down));
        assert_eq!(step_for(&Key::Home, true), Some(Step::First));
        assert_eq!(step_for(&Key::End, true), Some(Step::Last));
        assert_eq!(step_for(&Key::Tab, true), None);
    }

    #[test]
    fn a_move_stops_at_the_edges_of_the_grid() {
        // Seven cells in rows of three.
        for (at, step, to) in [
            (0, Step::Back, 0),
            (0, Step::Forward, 1),
            (6, Step::Forward, 6),
            (1, Step::Up, 1),
            (4, Step::Up, 1),
            (1, Step::Down, 4),
            (4, Step::Down, 6),
            (6, Step::Down, 6),
            (3, Step::Down, 6),
            (5, Step::First, 0),
            (0, Step::Last, 6),
        ] {
            assert_eq!(grid_step(at, 7, 3, step), to, "{at} {step:?}");
        }
        // A grid that reports no columns moves like a list.
        assert_eq!(grid_step(2, 7, 0, Step::Down), 3);
        assert_eq!(grid_step(0, 0, 3, Step::Forward), 0);
    }
}
