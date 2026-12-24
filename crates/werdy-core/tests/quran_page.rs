//! What the Quran page asks of the mushaf (#530): the juz and page grids, how
//! fresh a page is, and what a person picks as memorised before werdy.

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

use std::collections::BTreeMap;
use std::ops::Range;

use werdy_core::{
    Amount, Direction, Error, HalfAyahs, Held, MemorisedPick, Mushaf, QuranCell, QuranLog,
    QuranLogKind, WerdyDay, days_since, freshness, suggested_log_kind,
};

type TestResult = Result<(), Error>;

/// Three surahs of 3, 5 and 2 ayahs, so 20 half ayahs, on four pages:
///
/// | page | ayahs | half ayahs |
/// | 1 | 1:1 to 1:3 | 0 to 6 |
/// | 2 | 2:1 to 2:3 | 6 to 12 |
/// | 3 | 2:4 to 3:1 | 12 to 18 |
/// | 4 | 3:2 | 18 to 20 |
///
/// The second of the two juz starts at 2:3, in the middle of page 2.
fn mushaf() -> Result<Mushaf, Error> {
    Mushaf::new(
        &[3, 5, 2],
        &[(1, 1), (2, 3)],
        &[(1, 1), (2, 1), (2, 4), (3, 2)],
    )
}

fn halves<const N: usize>(ranges: [Range<u32>; N]) -> HalfAyahs {
    HalfAyahs::new(ranges)
}

fn day(day: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 12, day)
}

#[test]
fn a_juz_grid_holds_every_page_the_juz_touches() -> TestResult {
    let mushaf = mushaf()?;
    assert_eq!(mushaf.juz_pages(1), Some(1..=2));
    assert_eq!(mushaf.juz_pages(2), Some(2..=4));
    assert_eq!(mushaf.juz_pages(0), None);
    assert_eq!(mushaf.juz_pages(3), None);
    Ok(())
}

#[test]
fn a_set_covers_a_stretch_only_when_it_holds_all_of_it() {
    let held = halves([0..6, 8..12]);
    assert!(held.covers(&(0..6)));
    assert!(held.covers(&(9..11)));
    assert!(!held.covers(&(6..12)));
    assert!(!held.covers(&(12..14)));
}

#[test]
fn a_stretch_can_be_added_to_or_taken_from_a_set() {
    let held = halves([0..6, 8..12]);
    assert_eq!(held.with(&(6..8)), halves([0..12]));
    assert_eq!(held.without(&(4..10)), halves([0..4, 10..12]));
    assert_eq!(held.without(&(2..4)), halves([0..2, 4..6, 8..12]));
    assert_eq!(held.without(&(12..20)), held);
}

#[test]
fn a_run_of_surahs_starts_at_one_end_and_holds_the_last_one_named() -> TestResult {
    let mushaf = mushaf()?;
    assert_eq!(mushaf.surah_run(Direction::FromStart, 2), halves([0..16]));
    assert_eq!(mushaf.surah_run(Direction::FromEnd, 2), halves([6..20]));
    assert_eq!(mushaf.surah_run(Direction::FromEnd, 3), halves([16..20]));
    for out_of_range in [0, 4, u32::MAX] {
        assert!(
            mushaf
                .surah_run(Direction::FromStart, out_of_range)
                .is_empty()
        );
        assert!(
            mushaf
                .surah_run(Direction::FromEnd, out_of_range)
                .is_empty()
        );
    }
    Ok(())
}

// The hidden ways keep what they were given and none of it is saved.
#[test]
fn a_pick_holds_only_the_way_that_is_chosen() -> TestResult {
    let mushaf = mushaf()?;
    let mut pick = MemorisedPick::new(Direction::FromEnd);
    assert_eq!(pick.way(), Some(Direction::FromEnd));
    assert!(pick.held(&mushaf).is_empty());
    pick.set_run(Direction::FromEnd, Some(3));
    assert_eq!(pick.held(&mushaf), halves([16..20]));

    // The other end replaces the run. It never adds a second one.
    pick.set_way(Some(Direction::FromStart));
    assert!(pick.held(&mushaf).is_empty());
    pick.set_run(Direction::FromStart, Some(1));
    assert_eq!(pick.held(&mushaf), halves([0..6]));

    pick.set_way(None);
    assert!(pick.held(&mushaf).is_empty());
    pick.toggle(&(6..16));
    assert_eq!(pick.held(&mushaf), halves([6..16]));

    pick.set_way(Some(Direction::FromEnd));
    assert_eq!(pick.run(Direction::FromEnd), Some(3));
    assert_eq!(pick.held(&mushaf), halves([16..20]));
    Ok(())
}

#[test]
fn a_saved_answer_of_one_run_opens_on_its_end() -> TestResult {
    let mushaf = mushaf()?;
    for (saved, default, direction, surah) in [
        (
            halves([16..20]),
            Direction::FromStart,
            Direction::FromEnd,
            3,
        ),
        (halves([0..16]), Direction::FromEnd, Direction::FromStart, 2),
        // The whole mushaf is a run from either end, so the usual one.
        (halves([0..20]), Direction::FromEnd, Direction::FromEnd, 1),
        (
            halves([0..20]),
            Direction::FromStart,
            Direction::FromStart,
            3,
        ),
    ] {
        let mut pick = MemorisedPick::from_saved(&mushaf, saved.clone(), default);
        assert_eq!(pick.way(), Some(direction), "{saved:?}");
        assert_eq!(pick.run(direction), Some(surah), "{saved:?}");
        assert_eq!(pick.held(&mushaf), saved);
        // Choosing by oneself starts from the same answer.
        pick.set_way(None);
        assert_eq!(pick.held(&mushaf), saved);
    }
    Ok(())
}

// Opening and saving an old answer never loses anything.
#[test]
fn any_other_saved_answer_opens_on_the_own_pick_with_all_of_it() -> TestResult {
    let mushaf = mushaf()?;
    for saved in [
        halves([0..6, 16..20]),
        halves([8..10]),
        halves([0..3]),
        halves([0..6, 8..10, 16..20]),
    ] {
        let pick = MemorisedPick::from_saved(&mushaf, saved.clone(), Direction::FromEnd);
        assert_eq!(pick.way(), None, "{saved:?}");
        assert_eq!(pick.held(&mushaf), saved);
    }
    // Nothing saved, as after a skip, starts where a first answer does.
    let none = MemorisedPick::from_saved(&mushaf, HalfAyahs::default(), Direction::FromStart);
    assert_eq!(none, MemorisedPick::new(Direction::FromStart));
    Ok(())
}

#[test]
fn a_tap_on_a_partly_held_stretch_takes_all_of_it() -> TestResult {
    let mushaf = mushaf()?;
    let mut pick = MemorisedPick::from_saved(&mushaf, halves([0..8]), Direction::FromStart);
    assert_eq!(pick.way(), None);
    pick.toggle(&(6..16));
    assert_eq!(pick.held(&mushaf), halves([0..16]));
    pick.toggle(&(6..16));
    assert_eq!(pick.held(&mushaf), halves([0..6]));
    Ok(())
}

// Saving an end with no surah named would wipe what was saved before.
#[test]
fn an_end_with_no_surah_cannot_be_saved() -> TestResult {
    let mushaf = mushaf()?;
    let mut pick = MemorisedPick::from_saved(&mushaf, halves([16..20]), Direction::FromEnd);
    assert!(pick.can_save());
    pick.set_way(Some(Direction::FromStart));
    assert!(!pick.can_save());
    pick.set_run(Direction::FromStart, Some(1));
    assert!(pick.can_save());
    // An empty pick of one's own is how everything is cleared.
    pick.set_way(None);
    pick.toggle(&(16..20));
    assert!(pick.held(&mushaf).is_empty());
    assert!(pick.can_save());
    Ok(())
}

// Someone with no plan goes on from where their answer started.
#[test]
fn one_run_from_an_end_says_which_way_the_person_memorises() -> TestResult {
    let mushaf = mushaf()?;
    let (start, end) = (Direction::FromStart, Direction::FromEnd);
    for (saved, default, expected) in [
        (halves([0..16]), end, start),
        (halves([16..20]), end, end),
        (halves([16..20]), start, end),
        // Not one run, so the usual way.
        (halves([0..6, 16..20]), end, end),
        (halves([8..10]), start, start),
        (halves([0..3]), end, end),
        // Nothing, or all of it, says nothing.
        (HalfAyahs::default(), start, start),
        (halves([0..20]), end, end),
    ] {
        assert_eq!(
            mushaf.memorised_direction(&saved, default),
            expected,
            "{saved:?} {default:?}"
        );
    }
    Ok(())
}

// What a tap on a page or a juz offers to log.
#[test]
fn a_tap_offers_memorising_until_all_of_it_is_memorised() {
    let held = halves([0..8]);
    for (portion, kind) in [
        (halves([0..6]), QuranLogKind::Revised),
        (halves([6..12]), QuranLogKind::Memorised),
        (halves([12..18]), QuranLogKind::Memorised),
    ] {
        assert_eq!(suggested_log_kind(&held, &portion), kind, "{portion:?}");
    }
}

#[test]
fn the_juz_opened_first_is_where_the_next_memorising_is() -> TestResult {
    let mushaf = mushaf()?;
    let nothing = HalfAyahs::default();
    assert_eq!(mushaf.juz_to_open(&nothing, Direction::FromStart), 1);
    assert_eq!(mushaf.juz_to_open(&nothing, Direction::FromEnd), 2);
    assert_eq!(mushaf.juz_to_open(&halves([10..20]), Direction::FromEnd), 1);
    assert_eq!(
        mushaf.juz_to_open(&halves([0..12]), Direction::FromStart),
        2
    );
    // All memorised: the first in the direction.
    assert_eq!(mushaf.juz_to_open(&halves([0..20]), Direction::FromEnd), 2);
    Ok(())
}

#[test]
fn a_stretch_is_as_fresh_as_its_longest_unseen_memorised_page() -> TestResult {
    let mushaf = mushaf()?;
    let seen = BTreeMap::from([(1, day(20)?), (2, day(3)?), (3, day(1)?)]);
    let span = 0..12;
    assert_eq!(
        mushaf.oldest_seen(&halves([0..12]), &seen, &span),
        Some(Some(day(3)?))
    );
    // Page 2 is not memorised, so it says nothing.
    assert_eq!(
        mushaf.oldest_seen(&halves([0..6]), &seen, &span),
        Some(Some(day(20)?))
    );
    // A memorised page with no date is the oldest of all.
    assert_eq!(
        mushaf.oldest_seen(&halves([0..6, 18..20]), &seen, &(0..20)),
        Some(None)
    );
    assert_eq!(mushaf.oldest_seen(&halves([18..20]), &seen, &span), None);
    Ok(())
}

#[test]
fn days_since_a_day_count_from_today_and_never_below_zero() -> TestResult {
    assert_eq!(days_since(day(24)?, day(24)?), 0);
    assert_eq!(days_since(day(23)?, day(24)?), 1);
    assert_eq!(days_since(WerdyDay::new(2026, 11, 24)?, day(24)?), 30);
    // A device whose clock is ahead saw the page "today".
    assert_eq!(days_since(day(25)?, day(24)?), 0);
    Ok(())
}

#[test]
fn a_page_takes_the_first_band_it_was_seen_within() {
    let limits = [7, 30];
    for (days, band) in [(0, 0), (7, 0), (8, 1), (30, 1), (31, 2), (u32::MAX, 2)] {
        assert_eq!(freshness(Some(days), &limits), band, "{days} days");
    }
    // Never seen is the oldest band, however many bands there are.
    assert_eq!(freshness(None, &limits), 2);
    assert_eq!(freshness(None, &[3, 9, 40]), 3);
}

fn log(kind: QuranLogKind, day: Option<WerdyDay>, ranges: HalfAyahs) -> QuranLog {
    QuranLog { kind, day, ranges }
}

fn cell(number: u32, held: Held, amount: u64, of: u64, days: Option<u32>) -> QuranCell {
    let pages = |hundredths| Amount::from_hundredths(hundredths).unwrap_or(Amount::MAX);
    QuranCell {
        number,
        held,
        amount: pages(amount),
        of: pages(of),
        days,
    }
}

/// Page 1 and the first ayah of page 2 memorised before, page 3 memorised
/// three days ago, and part of page 1 revised yesterday.
fn logged() -> Result<Vec<QuranLog>, Error> {
    Ok(vec![
        log(QuranLogKind::Before, None, halves([0..8])),
        log(QuranLogKind::Memorised, Some(day(17)?), halves([12..18])),
        log(QuranLogKind::Revised, Some(day(19)?), halves([0..2])),
        // Revising what is not memorised holds nothing.
        log(QuranLogKind::Revised, Some(day(19)?), halves([18..20])),
    ])
}

#[test]
fn a_page_cell_says_what_is_held_and_when_it_was_last_seen() -> TestResult {
    let (mushaf, logs, today) = (mushaf()?, logged()?, day(20)?);

    assert_eq!(
        mushaf.page_cells(2, &logs, today),
        [
            cell(2, Held::Part, 30, 100, None),
            cell(3, Held::All, 100, 100, Some(3)),
            cell(4, Held::None, 0, 100, None),
        ]
    );
    assert_eq!(
        mushaf.page_cells(1, &logs, today)[0],
        cell(1, Held::All, 100, 100, Some(1))
    );
    assert_eq!(mushaf.page_cells(3, &logs, today), []);
    Ok(())
}

#[test]
fn a_juz_cell_counts_its_pages_and_takes_the_longest_unseen_one() -> TestResult {
    let (mushaf, logs, today) = (mushaf()?, logged()?, day(20)?);

    // The juz split page 2 between them, a third and two thirds of it.
    // Cells say their pages to one decimal.
    assert_eq!(
        mushaf.juz_cells(&logs, today),
        [
            cell(1, Held::Part, 130, 170, None),
            cell(2, Held::Part, 100, 230, Some(3)),
        ]
    );
    let all = [log(QuranLogKind::Before, None, halves([0..10]))];
    assert_eq!(
        mushaf.juz_cells(&all, today),
        [
            cell(1, Held::All, 170, 170, None),
            cell(2, Held::None, 0, 230, None),
        ]
    );
    Ok(())
}
