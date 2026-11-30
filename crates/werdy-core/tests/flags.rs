use werdy_core::{Error, FinishedDay, FlagState, Fraction, LoggedDay, is_flagged, is_under_logged};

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

fn known(day: LoggedDay) -> FinishedDay {
    FinishedDay::Known(day)
}

fn flag_with_defaults(days: &[FinishedDay]) -> Result<FlagState, Error> {
    is_flagged(days, Fraction::HALF, 2)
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
    let days = [
        known(logged(5, 5)),
        known(logged(5, 0)),
        known(logged(5, 1)),
    ];

    assert_eq!(flag_with_defaults(&days)?, FlagState::Flagged);
    Ok(())
}

#[test]
fn one_under_logged_day_does_not_flag() -> Result<(), Error> {
    let days = [known(logged(5, 5)), known(logged(5, 0))];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn day_with_a_note_breaks_a_run() -> Result<(), Error> {
    let days = [
        known(logged(5, 0)),
        known(with_note(5, 0)),
        known(logged(5, 0)),
    ];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn good_day_after_a_run_clears_the_flag() -> Result<(), Error> {
    let days = [
        known(logged(5, 0)),
        known(logged(5, 0)),
        known(logged(5, 4)),
    ];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn student_who_stops_opening_the_app_is_flagged_after_two_estimated_days() -> Result<(), Error> {
    // Days past the last uploaded boundary finish on the 24 hour estimate.
    // The caller passes them as normal finished days with no marks.
    let last_logged = known(logged(5, 5));
    let first_estimated = known(logged(5, 0));
    let second_estimated = known(logged(5, 0));

    assert_eq!(
        flag_with_defaults(&[last_logged, first_estimated])?,
        FlagState::NotFlagged
    );
    assert_eq!(
        flag_with_defaults(&[last_logged, first_estimated, second_estimated])?,
        FlagState::Flagged
    );
    Ok(())
}

#[test]
fn student_who_comes_back_and_logs_a_day_has_the_flag_cleared() -> Result<(), Error> {
    let days = [
        known(logged(5, 5)),
        known(logged(5, 0)),
        known(logged(5, 0)),
        known(logged(5, 3)),
    ];

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn student_with_no_upload_ever_is_unknown_not_flagged() -> Result<(), Error> {
    let days = [
        FinishedDay::Unknown,
        FinishedDay::Unknown,
        FinishedDay::Unknown,
    ];

    assert_eq!(flag_with_defaults(&days)?, FlagState::Unknown);
    Ok(())
}

#[test]
fn a_higher_fraction_turns_a_half_marked_day_under_logged() -> Result<(), Error> {
    let days = [known(logged(4, 2)), known(logged(4, 2))];
    let three_quarters = Fraction::from_ratio(3, 4)?;

    assert_eq!(flag_with_defaults(&days)?, FlagState::NotFlagged);
    assert_eq!(is_flagged(&days, three_quarters, 2)?, FlagState::Flagged);
    Ok(())
}

#[test]
fn a_longer_run_needs_more_under_logged_days() -> Result<(), Error> {
    let days = [
        known(logged(5, 5)),
        known(logged(5, 0)),
        known(logged(5, 0)),
    ];

    assert_eq!(flag_with_defaults(&days)?, FlagState::Flagged);
    assert_eq!(is_flagged(&days, Fraction::HALF, 3)?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn empty_list_is_not_flagged() -> Result<(), Error> {
    assert_eq!(flag_with_defaults(&[])?, FlagState::NotFlagged);
    Ok(())
}

#[test]
fn run_length_of_zero_is_an_error() {
    let days = [known(logged(5, 0))];

    assert_eq!(
        is_flagged(&days, Fraction::HALF, 0),
        Err(Error::InvalidFlagRun)
    );
}

#[test]
fn fraction_above_one_is_refused_before_it_reaches_the_rule() {
    assert_eq!(Fraction::from_ratio(3, 2), Err(Error::FractionOutOfRange));
}
