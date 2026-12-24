//! The rules of "what a confirm does to a deed" (#530).

use super::{Fill, PagesDeed, count_behind_logs, fill};
use crate::{Amount, Mark, Target};

fn pages(hundredths: u64) -> Amount {
    Amount::from_hundredths(hundredths).unwrap_or(Amount::MAX)
}

fn counted<'a>(target: &'a Target) -> PagesDeed<'a> {
    PagesDeed {
        target: Some(target),
        unit: "pages",
        places: 2,
    }
}

const PLAIN: PagesDeed = PagesDeed {
    target: None,
    unit: "pages",
    places: 2,
};

fn adds(before: u64, after: u64) -> Fill {
    Fill::Count {
        before: pages(before),
        after: pages(after),
    }
}

#[test]
fn a_log_adds_its_pages_to_what_the_deed_counts() -> Result<(), crate::Error> {
    let one = Target::new(Amount::whole(1), "pages")?;
    let half = Mark::partial_without_target();
    let log = pages(25);
    for (mark, logged, expected) in [
        (None, None, adds(0, 25)),
        (Some(Mark::Missed), None, adds(0, 25)),
        (Some(half), None, adds(50, 75)),
        (Some(Mark::Count(pages(30))), None, adds(30, 55)),
        // The logs took it past the target, so more pages still count.
        (
            Some(Mark::Count(pages(100))),
            Some(pages(100)),
            adds(100, 125),
        ),
    ] {
        assert_eq!(fill(mark, counted(&one), log, logged), expected, "{mark:?}");
    }
    Ok(())
}

// The check button stores the target as the count, so that is a hand Done.
#[test]
fn a_deed_done_by_hand_is_left_alone() -> Result<(), crate::Error> {
    let one = Target::new(Amount::whole(1), "pages")?;
    for (mark, logged) in [
        (Mark::Done, None),
        (Mark::Count(pages(100)), None),
        (Mark::Count(pages(300)), None),
        // Half logged, then the check button.
        (Mark::Count(pages(100)), Some(pages(50))),
    ] {
        let result = fill(Some(mark), counted(&one), pages(50), logged);
        assert_eq!(result, Fill::AlreadyDone, "{mark:?} {logged:?}");
        assert_eq!(result.mark(), None);
        assert!(!result.lists());
    }
    assert_eq!(
        fill(Some(Mark::Done), PLAIN, pages(50), None),
        Fill::AlreadyDone
    );
    Ok(())
}

#[test]
fn a_deed_without_a_target_is_marked_done_once() {
    for (mark, logged, expected) in [
        (None, None, Fill::Done),
        (Some(Mark::Missed), None, Fill::Done),
        (Some(Mark::Done), Some(pages(50)), Fill::DoneByLog),
    ] {
        let result = fill(mark, PLAIN, pages(50), logged);
        assert_eq!(result, expected, "{mark:?}");
        assert!(result.lists());
    }
}

#[test]
fn a_target_in_another_unit_is_not_touched() -> Result<(), crate::Error> {
    let times = Target::new(Amount::whole(3), "times")?;
    let result = fill(None, counted(&times), pages(100), None);
    assert_eq!(result, Fill::OtherUnit);
    assert!(!result.lists());
    Ok(())
}

#[test]
fn a_count_behind_its_logs_is_reported() -> Result<(), crate::Error> {
    let one = Target::new(Amount::whole(1), "pages")?;
    let logged = pages(150);
    for (mark, behind) in [
        (Some(Mark::Count(pages(100))), Some(pages(100))),
        (Some(Mark::Count(pages(150))), None),
        (Some(Mark::Count(pages(200))), None),
        (Some(Mark::Done), None),
        (None, Some(Amount::ZERO)),
    ] {
        let result = count_behind_logs(mark, counted(&one), logged);
        assert_eq!(result, behind, "{mark:?}");
    }
    assert_eq!(count_behind_logs(None, PLAIN, logged), None);
    Ok(())
}
