//! Under logged days and the cohort flag (decision 0053, #236).

use werdy_core::{
    DAY_MILLIS, DayNote, DeedId, DeedNote, Error, ExcuseCredit, FlagState, Fraction, LoggedDay,
    NoteId, WerdyDay, estimated_finished_days, has_note, is_flagged, is_under_logged,
};

const UPLOADED: bool = true;
const NEVER_UPLOADED: bool = false;

fn logged(due: u32, marked: u32) -> LoggedDay {
    LoggedDay {
        due,
        marked,
        has_note: false,
    }
}

fn with_note(due: u32, marked: u32) -> LoggedDay {
    LoggedDay {
        due,
        marked,
        has_note: true,
    }
}

fn flag_with_defaults(days: &[LoggedDay]) -> Result<FlagState, Error> {
    is_flagged(UPLOADED, days, Fraction::HALF, 2)
}

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 11, number)
}

fn deed_note(on: WerdyDay, credit: ExcuseCredit) -> Result<DeedNote, Error> {
    DeedNote::new(NoteId(1), on, "tired", credit, vec![DeedId(1)], on)
}

#[test]
fn day_with_due_deeds_and_no_marks_is_under_logged() {
    assert!(is_under_logged(&logged(5, 0), Fraction::HALF));
}

#[test]
fn day_with_exactly_half_marked_is_not_under_logged() {
    assert!(!is_under_logged(&logged(6, 3), Fraction::HALF));
}

#[test]
fn day_with_one_mark_under_half_is_under_logged() {
    assert!(is_under_logged(&logged(6, 2), Fraction::HALF));
}

#[test]
fn odd_due_count_with_two_of_five_marked_is_under_logged() {
    assert!(is_under_logged(&logged(5, 2), Fraction::HALF));
}

#[test]
fn odd_due_count_with_three_of_five_marked_is_not_under_logged() {
    assert!(!is_under_logged(&logged(5, 3), Fraction::HALF));
}

#[test]
fn day_with_a_note_and_no_marks_is_not_under_logged() {
    assert!(!is_under_logged(&with_note(5, 0), Fraction::HALF));
}

#[test]
fn day_with_no_due_deeds_is_not_under_logged() {
    assert!(!is_under_logged(&logged(0, 0), Fraction::HALF));
}

#[test]
fn day_with_more_marks_than_due_deeds_is_not_under_logged() {
    assert!(!is_under_logged(&logged(2, 5), Fraction::HALF));
}

#[test]
fn run_of_two_under_logged_days_flags_the_student() -> Result<(), Error> {
    let days = [logged(5, 5), logged(5, 0), logged(5, 1)];

    assert_eq!(flag_with_defaults(&days)?, FlagState::Flagged);
    Ok(())
}

#[test]
fn one_under_logged_day_does_not_flag() -> Result<(), Error> {
    let days = [logged(5, 5), logged(5, 0)];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn day_with_a_note_breaks_a_run() -> Result<(), Error> {
    let days = [logged(5, 0), with_note(5, 0), logged(5, 0)];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn day_with_no_due_deeds_inside_a_run_breaks_it() -> Result<(), Error> {
    let days = [logged(5, 0), logged(0, 0), logged(5, 0)];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn good_day_after_a_run_clears_the_flag() -> Result<(), Error> {
    let days = [logged(5, 0), logged(5, 0), logged(5, 4)];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn student_who_stops_opening_the_app_is_flagged_after_two_estimated_days() -> Result<(), Error> {
    // The last uploaded day was fully logged and ended at `last_end`. The
    // phone uploads nothing more, so later days finish on the 24 hour
    // estimate, with no marks.
    let last_end: i64 = 1_800_000_000_000;
    let hour: i64 = 3_600_000;
    let days_by = |now: i64| -> Vec<LoggedDay> {
        let estimated = estimated_finished_days(last_end, now);
        let mut days = vec![logged(5, 5)];
        days.extend((0..estimated).map(|_| logged(5, 0)));
        days
    };

    let one_day_later = days_by(last_end + DAY_MILLIS + hour);
    let two_days_later = days_by(last_end + 2 * DAY_MILLIS);

    assert_eq!(one_day_later.len(), 2);
    assert_eq!(flag_with_defaults(&one_day_later)?, FlagState::NotFlagged);
    assert_eq!(two_days_later.len(), 3);
    assert_eq!(flag_with_defaults(&two_days_later)?, FlagState::Flagged);
    Ok(())
}

#[test]
fn student_who_comes_back_and_logs_a_day_has_the_flag_cleared() -> Result<(), Error> {
    let days = [logged(5, 5), logged(5, 0), logged(5, 0), logged(5, 3)];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn student_with_no_upload_ever_is_unknown_not_flagged() -> Result<(), Error> {
    let days = [logged(5, 0), logged(5, 0), logged(5, 0)];

    assert_eq!(
        is_flagged(NEVER_UPLOADED, &days, Fraction::HALF, 2)?,
        FlagState::Unknown
    );
    Ok(())
}

#[test]
fn student_with_no_upload_ever_and_no_days_is_unknown() -> Result<(), Error> {
    assert_eq!(
        is_flagged(NEVER_UPLOADED, &[], Fraction::HALF, 2)?,
        FlagState::Unknown
    );
    Ok(())
}

#[test]
fn a_higher_fraction_turns_a_half_marked_day_under_logged() -> Result<(), Error> {
    let days = [logged(4, 2), logged(4, 2)];
    let three_quarters = Fraction::from_ratio(3, 4)?;

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    assert_eq!(
        is_flagged(UPLOADED, &days, three_quarters, 2)?,
        FlagState::Flagged
    );
    Ok(())
}

#[test]
fn a_longer_run_needs_more_under_logged_days() -> Result<(), Error> {
    let days = [logged(5, 5), logged(5, 0), logged(5, 0)];

    assert_eq!(flag_with_defaults(&days)?, FlagState::Flagged);
    assert_eq!(
        is_flagged(UPLOADED, &days, Fraction::HALF, 3)?,
        FlagState::NotFlagged
    );
    Ok(())
}

#[test]
fn empty_list_after_an_upload_is_not_flagged() -> Result<(), Error> {
    assert_eq!(flag_with_defaults(&[])?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn run_length_of_zero_is_an_error() {
    let days = [logged(5, 0)];

    assert_eq!(
        is_flagged(UPLOADED, &days, Fraction::HALF, 0),
        Err(Error::InvalidFlagRun)
    );
    assert_eq!(
        is_flagged(NEVER_UPLOADED, &days, Fraction::HALF, 0),
        Err(Error::InvalidFlagRun)
    );
}

#[test]
fn fraction_above_one_is_refused_before_it_reaches_the_rule() {
    assert_eq!(Fraction::from_ratio(3, 2), Err(Error::FractionOutOfRange));
}

#[test]
fn no_estimated_day_before_a_full_day_has_passed() {
    let last_end: i64 = 1_800_000_000_000;

    assert_eq!(estimated_finished_days(last_end, last_end), 0);
    assert_eq!(
        estimated_finished_days(last_end, last_end + DAY_MILLIS - 1),
        0
    );
}

#[test]
fn an_estimated_day_finishes_exactly_24_hours_after_the_last_end() {
    let last_end: i64 = 1_800_000_000_000;

    assert_eq!(estimated_finished_days(last_end, last_end + DAY_MILLIS), 1);
    assert_eq!(
        estimated_finished_days(last_end, last_end + 3 * DAY_MILLIS + 5),
        3
    );
}

#[test]
fn a_time_before_the_last_end_adds_no_estimated_day() {
    let last_end: i64 = 1_800_000_000_000;

    assert_eq!(estimated_finished_days(last_end, last_end - 1), 0);
    assert_eq!(
        estimated_finished_days(last_end, last_end - 5 * DAY_MILLIS),
        0
    );
}

#[test]
fn extreme_times_saturate_instead_of_overflowing() {
    assert_eq!(estimated_finished_days(i64::MAX, i64::MIN), 0);
    assert_eq!(
        estimated_finished_days(i64::MIN, i64::MAX),
        (i64::MAX / DAY_MILLIS).unsigned_abs()
    );
}

#[test]
fn legacy_day_note_alone_counts_as_a_note() -> Result<(), Error> {
    let on = day(10)?;
    let legacy = DayNote::new("travel", ExcuseCredit::Full, on)?;

    assert!(has_note(on, Some(&legacy), &[]));
    Ok(())
}

#[test]
fn deed_note_alone_counts_as_a_note() -> Result<(), Error> {
    let on = day(10)?;
    let notes = [deed_note(on, ExcuseCredit::Half)?];

    assert!(has_note(on, None, &notes));
    Ok(())
}

#[test]
fn notes_with_no_credit_still_count_as_a_note() -> Result<(), Error> {
    let on = day(10)?;
    let legacy = DayNote::new("busy", ExcuseCredit::None, on)?;
    let notes = [deed_note(on, ExcuseCredit::None)?];

    assert!(has_note(on, Some(&legacy), &[]));
    assert!(has_note(on, None, &notes));
    Ok(())
}

#[test]
fn day_with_no_note_has_none_even_when_another_day_has_one() -> Result<(), Error> {
    let notes = [deed_note(day(9)?, ExcuseCredit::Full)?];

    assert!(!has_note(day(10)?, None, &[]));
    assert!(!has_note(day(10)?, None, &notes));
    Ok(())
}
