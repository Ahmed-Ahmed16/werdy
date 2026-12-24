//! The Quran page's rules (#530) on a small made up mushaf. The shipped data
//! is checked in `werdy-data`.

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

use std::collections::BTreeMap;
use std::ops::Range;

use werdy_core::{
    Amount, Direction, Error, HalfAyahs, LogFill, Mark, Mushaf, PageHalf, QuranLog, QuranLogKind,
    Revision, WerdyDay, mark_after_delete, memorised,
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

fn hundredths(value: u64) -> Amount {
    Amount::from_hundredths(value).unwrap_or(Amount::MAX)
}

#[test]
fn surahs_juz_and_pages_are_stretches_of_half_ayahs() -> TestResult {
    let mushaf = mushaf()?;
    assert_eq!(
        (
            mushaf.surah_count(),
            mushaf.juz_count(),
            mushaf.page_count()
        ),
        (3, 2, 4)
    );
    assert_eq!(mushaf.surah(2), Some(6..16));
    assert_eq!(mushaf.juz(1), Some(0..10));
    assert_eq!(mushaf.juz(2), Some(10..20));
    assert_eq!(mushaf.page(4), Some(18..20));
    assert_eq!(mushaf.half_page(2, PageHalf::First), Some(6..9));
    assert_eq!(mushaf.half_page(2, PageHalf::Second), Some(9..12));
    assert_eq!(mushaf.half_page(5, PageHalf::First), None);
    for number in [0, 9, u32::MAX] {
        assert_eq!(mushaf.surah(number), None);
        assert_eq!(mushaf.juz(number), None);
        assert_eq!(mushaf.page(number), None);
    }
    Ok(())
}

#[test]
fn a_layout_that_does_not_add_up_is_refused() {
    let pages: &[(u32, u32)] = &[(1, 1)];
    for (why, surahs, juz, pages) in [
        ("no surah", &[][..], pages, pages),
        ("a surah with no ayah", &[3, 0][..], pages, pages),
        ("too many ayahs", &[u32::MAX, 1][..], pages, pages),
        ("no juz", &[3][..], &[][..], pages),
        ("no page", &[3][..], pages, &[][..]),
        ("not from the start", &[3][..], pages, &[(1, 2)][..]),
        ("not rising", &[3][..], pages, &[(1, 1), (1, 3), (1, 2)][..]),
        ("twice", &[3][..], pages, &[(1, 1), (1, 1)][..]),
        ("surah 0", &[3][..], pages, &[(1, 1), (0, 1)][..]),
        ("no such surah", &[3][..], pages, &[(1, 1), (2, 1)][..]),
        ("ayah 0", &[3, 3][..], pages, &[(1, 1), (2, 0)][..]),
        ("no such ayah", &[3, 3][..], pages, &[(1, 1), (1, 4)][..]),
    ] {
        assert_eq!(
            Mushaf::new(surahs, juz, pages),
            Err(Error::InvalidMushaf),
            "{why}"
        );
    }
}

#[test]
fn ranges_that_overlap_or_touch_become_one() {
    let set = halves([8..10, 0..4, 2..5, 5..6, 7..7]);
    assert_eq!(set.ranges(), [0..6, 8..10]);
    assert_eq!(halves([0..6, 8..10, 6..8]).ranges(), [0..10]);
    assert!(set.contains(9));
    assert!(!set.contains(6));
    assert!(halves([3..3]).is_empty());
}

#[test]
fn a_page_is_one_however_it_is_cut() -> TestResult {
    let mushaf = mushaf()?;
    for page in 1..=4 {
        let all = mushaf.page(page).ok_or(Error::InvalidMushaf)?;
        assert_eq!(mushaf.amount(&halves([all.clone()])), Amount::whole(1));
        for half in [PageHalf::First, PageHalf::Second] {
            let half = mushaf.half_page(page, half).ok_or(Error::InvalidMushaf)?;
            assert_eq!(
                mushaf.amount(&halves([half])),
                hundredths(50),
                "page {page}"
            );
        }
        let pieces = all.map(|half| mushaf.amount(&halves([half..half + 1])));
        let total = pieces.fold(Amount::ZERO, Amount::saturating_add);
        assert_eq!(total, Amount::whole(1), "page {page}");
    }
    Ok(())
}

#[test]
fn an_amount_adds_up_each_page_it_touches() -> TestResult {
    let mushaf = mushaf()?;
    // Page 1 has 3 ayahs, so one half ayah is a sixth of it.
    assert_eq!(mushaf.amount(&halves([0..1])), hundredths(17));
    // Surah 2 is page 2 and two thirds of page 3.
    assert_eq!(mushaf.amount(&halves([6..16])), hundredths(167));
    assert_eq!(mushaf.amount(&halves([0..3, 18..19])), hundredths(100));
    // Nothing after the end of the mushaf counts.
    assert_eq!(mushaf.amount(&halves([0..u32::MAX])), Amount::whole(4));
    assert_eq!(mushaf.amount(&halves([])), Amount::ZERO);
    Ok(())
}

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 12, number)
}

fn before(range: Range<u32>) -> QuranLog {
    QuranLog {
        kind: QuranLogKind::Before,
        day: None,
        ranges: halves([range]),
    }
}

fn memorised_on(number: u8, range: Range<u32>) -> Result<QuranLog, Error> {
    Ok(QuranLog {
        kind: QuranLogKind::Memorised,
        day: Some(day(number)?),
        ranges: halves([range]),
    })
}

fn revised_on(number: u8, range: Range<u32>) -> Result<QuranLog, Error> {
    Ok(QuranLog {
        kind: QuranLogKind::Revised,
        day: Some(day(number)?),
        ranges: halves([range]),
    })
}

#[test]
fn memorised_is_what_came_before_and_what_was_memorised_since() -> TestResult {
    let logs = [before(0..6), memorised_on(2, 3..9)?, revised_on(3, 12..20)?];
    assert_eq!(memorised(&logs), halves([0..9]));
    assert_eq!(memorised(&[]), halves([]));
    Ok(())
}

#[test]
fn a_page_was_last_seen_on_the_latest_day_a_log_covers_any_of_it() -> TestResult {
    let logs = [
        before(0..20),
        revised_on(9, 0..1)?,
        memorised_on(5, 0..3)?,
        revised_on(7, 7..13)?,
    ];
    // Page 4 has only "before", which has no date.
    assert_eq!(
        mushaf()?.last_seen(&logs),
        BTreeMap::from([(1, day(9)?), (2, day(7)?), (3, day(7)?)])
    );
    Ok(())
}

#[test]
fn the_next_portion_follows_the_chosen_direction_surah_by_surah() -> TestResult {
    let mushaf = mushaf()?;
    let nothing = halves([]);
    for (direction, amount, expected) in [
        (Direction::FromStart, 50, halves([0..3])),
        // From the end: surah 3 first, read forward. A half ayah there is not
        // a whole step of the amount, so the portion passes it a little.
        (Direction::FromEnd, 50, halves([16..19])),
        // All of surah 3, then on to the start of surah 2.
        (Direction::FromEnd, 200, halves([6..10, 16..20])),
        (Direction::FromStart, 0, halves([])),
    ] {
        assert_eq!(
            mushaf.next_to_memorise(&nothing, direction, hundredths(amount)),
            expected,
            "{direction:?} {amount}"
        );
    }
    Ok(())
}

#[test]
fn the_next_portion_takes_only_what_is_not_memorised() -> TestResult {
    let mushaf = mushaf()?;
    let held = halves([0..4, 5..6]);
    assert_eq!(
        mushaf.next_to_memorise(&held, Direction::FromStart, hundredths(50)),
        halves([4..5, 6..9])
    );
    // Less is left than the amount, or nothing at all.
    let nearly = halves([0..19]);
    assert_eq!(
        mushaf.next_to_memorise(&nearly, Direction::FromEnd, hundredths(100)),
        halves([19..20])
    );
    assert_eq!(
        mushaf.next_to_memorise(&halves([0..20]), Direction::FromEnd, hundredths(100)),
        halves([])
    );
    Ok(())
}

#[test]
fn revision_takes_pages_never_revised_first_then_the_oldest_seen() -> TestResult {
    let mushaf = mushaf()?;
    // Pages 3 and 4 have only "before". Page 2 was seen before page 1.
    let logs = [before(0..20), revised_on(5, 0..6)?, revised_on(3, 6..12)?];
    for (plan, expected) in [
        (100, halves([12..18])),
        (200, halves([12..20])),
        (300, halves([6..20])),
        (900, halves([0..20])),
    ] {
        assert_eq!(
            mushaf.next_to_revise(&logs, day(10)?, hundredths(plan)),
            Revision::Portion(expected),
            "{plan}"
        );
    }
    Ok(())
}

#[test]
fn a_page_dated_after_today_is_not_offered() -> TestResult {
    let logs = [before(0..6), revised_on(11, 0..6)?];
    assert_eq!(
        mushaf()?.next_to_revise(&logs, day(10)?, hundredths(100)),
        Revision::Portion(halves([]))
    );
    Ok(())
}

#[test]
fn revision_takes_only_the_memorised_part_of_a_page() -> TestResult {
    let logs = [before(0..3), before(14..20)];
    // Half of page 1, then two thirds of page 3, which passes the plan.
    assert_eq!(
        mushaf()?.next_to_revise(&logs, day(10)?, hundredths(100)),
        Revision::Portion(halves([0..3, 14..18]))
    );
    assert_eq!(
        mushaf()?.next_to_revise(&[], day(10)?, hundredths(100)),
        Revision::Portion(halves([]))
    );
    Ok(())
}

#[test]
fn todays_work_counts_toward_the_plan_and_is_not_offered_again() -> TestResult {
    let mushaf = mushaf()?;
    let logs = [
        before(0..20),
        memorised_on(10, 12..18)?,
        revised_on(10, 18..20)?,
    ];
    // Of a plan of 2, page 4 is 1. Page 3 was memorised today.
    assert_eq!(
        mushaf.next_to_revise(&logs, day(10)?, hundredths(200)),
        Revision::Portion(halves([0..6]))
    );
    assert_eq!(
        mushaf.next_to_revise(&logs, day(10)?, hundredths(100)),
        Revision::Done
    );
    // The same page revised again counts again.
    let twice = [revised_on(10, 18..20)?, revised_on(10, 18..20)?];
    assert_eq!(
        mushaf.next_to_revise(&twice, day(10)?, hundredths(200)),
        Revision::Done
    );
    Ok(())
}

#[test]
fn deleting_a_log_takes_back_only_what_it_wrote() {
    let count = |value| Mark::Count(hundredths(value));
    let one_page = LogFill::Pages(Amount::whole(1));
    let last_log = LogFill::Done {
        another_remains: false,
    };
    let other_log_left = LogFill::Done {
        another_remains: true,
    };
    for (mark, fill, expected) in [
        (count(250), one_page, Some(count(150))),
        (count(150), LogFill::Pages(hundredths(100)), Some(count(50))),
        // At zero or below the mark is cleared, not missed.
        (count(100), one_page, None),
        (count(50), one_page, None),
        // Done, partial and missed on a counted deed were set by hand.
        (Mark::Done, one_page, Some(Mark::Done)),
        (Mark::Missed, one_page, Some(Mark::Missed)),
        (
            Mark::partial_without_target(),
            one_page,
            Some(Mark::partial_without_target()),
        ),
        (Mark::Done, last_log, None),
        (Mark::Done, other_log_left, Some(Mark::Done)),
        (Mark::Missed, last_log, Some(Mark::Missed)),
    ] {
        assert_eq!(mark_after_delete(mark, fill), expected, "{mark:?} {fill:?}");
    }
}

// One surah on two pages of thirty ayahs, so a half ayah is 0.02 of a page.
#[test]
fn a_logged_amount_has_one_decimal_and_is_never_whole_before_it_is() -> TestResult {
    let long = Mushaf::new(&[60], &[(1, 1)], &[(1, 1), (1, 31)])?;
    for (range, exact, said) in [
        (0..0, 0, 0),
        (0..1, 2, 10),
        (0..29, 48, 50),
        (0..31, 52, 50),
        (0..33, 55, 60),
        (0..119, 198, 190),
        (0..120, 200, 200),
    ] {
        let set = halves([range.clone()]);
        assert_eq!(long.amount(&set), hundredths(exact), "{range:?}");
        assert_eq!(long.log_amount(&set), hundredths(said), "{range:?}");
    }
    Ok(())
}

#[test]
fn a_portion_names_each_run_of_pages_and_its_surahs_in_order() -> TestResult {
    let mushaf = mushaf()?;
    let apart = halves([0..2, 12..16]);
    assert_eq!(mushaf.page_runs(&apart), [(1, 1), (3, 3)]);
    assert_eq!(mushaf.page_runs(&halves([4..8])), [(1, 2)]);

    let surahs = |direction| {
        let passages = mushaf.passages(&apart, direction);
        passages
            .iter()
            .map(|passage| (passage.surah, passage.from, passage.to))
            .collect::<Vec<_>>()
    };
    assert_eq!(surahs(Direction::FromStart), [(1, 1, 1), (2, 4, 5)]);
    assert_eq!(surahs(Direction::FromEnd), [(2, 4, 5), (1, 1, 1)]);
    Ok(())
}
