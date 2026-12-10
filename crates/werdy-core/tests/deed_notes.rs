//! Notes that cover chosen deeds (decision 0054, #217, #223).

use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, DayNote, Deed, DeedId, DeedNote, DeedRule, Error, ExcuseCredit,
    Fraction, Mark, MarkEntry, NoteId, OwnerRecords, Schedule, SlotKey, Weight, WerdyDay,
    day_has_any_note, score, should_prompt_for_note, yellow_deeds_on,
};

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;
type DayNotes = BTreeMap<WerdyDay, DayNote>;

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 10, number)
}

fn deed(id: u64, created_on: WerdyDay) -> Deed {
    Deed::new(
        DeedId(id),
        created_on,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
            weight: Weight::DEFAULT,
            catch_up: true,
        },
    )
}

fn half() -> Result<Mark, Error> {
    Ok(Mark::Partial(Fraction::from_ratio(1, 4)?))
}

fn mark(deed_id: u64, on: WerdyDay, mark: Mark) -> ((DeedId, WerdyDay), MarkEntry) {
    ((DeedId(deed_id), on), MarkEntry::new(mark, on))
}

fn note(id: u64, on: WerdyDay, credit: ExcuseCredit, deeds: &[u64]) -> Result<DeedNote, Error> {
    DeedNote::new(
        NoteId(id.into()),
        on,
        "ill",
        credit,
        deeds.iter().map(|deed| DeedId(*deed)).collect(),
        on,
    )
}

/// Earned score of one finished day, as a float.
#[allow(clippy::expect_used)]
fn earned(
    deeds: &[Deed],
    marks: &Marks,
    day_notes: &DayNotes,
    deed_notes: &[DeedNote],
    scored_day: WerdyDay,
) -> f64 {
    let today = scored_day.next().expect("next day exists");
    score(
        &OwnerRecords {
            deeds,
            marks,
            day_notes,
            deed_notes,
            calendar: CalendarSettings::default(),
        },
        &[scored_day],
        today,
    )
    .expect("test score fits")
    .earned
    .as_f64()
}

// Old day notes keep their score.

#[test]
fn legacy_half_note_scores_as_before_on_old_day() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [
        deed(1, scored_day),
        deed(2, scored_day),
        deed(3, scored_day),
    ];
    let marks = Marks::from([
        mark(1, scored_day, Mark::Done),
        mark(2, scored_day, Mark::Missed),
    ]);
    let day_notes = DayNotes::from([(
        scored_day,
        DayNote::new("ill", ExcuseCredit::Half, scored_day)?,
    )]);

    // Done is 1, Missed and unmarked both lift to a half: 2.
    assert_eq!(earned(&deeds, &marks, &day_notes, &[], scored_day), 2.0);
    Ok(())
}

#[test]
fn legacy_full_note_lifts_missed_to_one() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day), deed(2, scored_day)];
    let marks = Marks::from([mark(1, scored_day, Mark::Missed)]);
    let day_notes = DayNotes::from([(
        scored_day,
        DayNote::new("ill", ExcuseCredit::Full, scored_day)?,
    )]);

    assert_eq!(earned(&deeds, &marks, &day_notes, &[], scored_day), 2.0);
    Ok(())
}

// New notes.

#[test]
fn new_note_lifts_partial_to_credit() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day), deed(2, scored_day)];
    let marks = Marks::from([mark(1, scored_day, half()?), mark(2, scored_day, half()?)]);
    let notes = [note(1, scored_day, ExcuseCredit::Half, &[1])?];

    // Deed 1 lifts from a quarter to a half; deed 2 is not covered.
    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        0.75
    );
    Ok(())
}

#[test]
fn new_note_keeps_a_partial_that_is_already_higher() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day)];
    let marks = Marks::from([mark(
        1,
        scored_day,
        Mark::Partial(Fraction::from_ratio(3, 4)?),
    )]);
    let notes = [note(1, scored_day, ExcuseCredit::Half, &[1])?];

    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        0.75
    );
    Ok(())
}

#[test]
fn new_note_on_done_deed_lifts_nothing() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day)];
    let marks = Marks::from([mark(1, scored_day, Mark::Done)]);
    let notes = [note(1, scored_day, ExcuseCredit::Half, &[1])?];

    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        1.0
    );
    Ok(())
}

#[test]
fn covered_deed_marked_missed_stays_lifted() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day)];
    let marks = Marks::from([mark(1, scored_day, Mark::Missed)]);
    let notes = [note(1, scored_day, ExcuseCredit::Full, &[1])?];

    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        1.0
    );
    Ok(())
}

#[test]
fn new_note_does_not_lift_deeds_it_does_not_cover() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day), deed(2, scored_day)];
    let marks = Marks::from([mark(1, scored_day, half()?)]);
    let notes = [note(1, scored_day, ExcuseCredit::Full, &[1])?];

    // Deed 1 lifts to 1; deed 2 stays unmarked at 0.
    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        1.0
    );
    Ok(())
}

#[test]
fn two_notes_one_deed_best_credit_not_sum() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day)];
    let marks = Marks::from([mark(1, scored_day, half()?)]);
    let notes = [
        note(1, scored_day, ExcuseCredit::Half, &[1])?,
        note(2, scored_day, ExcuseCredit::Half, &[1])?,
    ];
    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        0.5
    );

    let better = [
        note(1, scored_day, ExcuseCredit::Half, &[1])?,
        note(2, scored_day, ExcuseCredit::Full, &[1])?,
    ];
    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &better, scored_day),
        1.0
    );
    Ok(())
}

#[test]
fn legacy_and_new_note_same_day_take_max_per_deed() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day), deed(2, scored_day)];
    let marks = Marks::from([mark(1, scored_day, half()?)]);
    let day_notes = DayNotes::from([(
        scored_day,
        DayNote::new("ill", ExcuseCredit::Half, scored_day)?,
    )]);
    let notes = [note(1, scored_day, ExcuseCredit::Full, &[1])?];

    // Deed 1: max(quarter, half, full) = 1. Deed 2: legacy half.
    assert_eq!(earned(&deeds, &marks, &day_notes, &notes, scored_day), 1.5);
    Ok(())
}

#[test]
fn note_on_not_due_or_unknown_deed_changes_nothing() -> Result<(), Error> {
    let scored_day = day(10)?;
    // Deed 2 starts the next day, so it is not due on the scored day.
    let deeds = [deed(1, scored_day), deed(2, day(11)?)];
    let marks = Marks::from([mark(1, scored_day, half()?)]);
    let notes = [note(1, scored_day, ExcuseCredit::Full, &[2, 99])?];

    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        0.25
    );
    Ok(())
}

#[test]
fn note_on_another_day_changes_nothing() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day)];
    let marks = Marks::from([mark(1, scored_day, half()?)]);
    let notes = [note(1, day(9)?, ExcuseCredit::Full, &[1])?];

    assert_eq!(
        earned(&deeds, &marks, &DayNotes::new(), &notes, scored_day),
        0.25
    );
    Ok(())
}

#[test]
fn credit_none_lifts_nothing_but_counts_as_any_note() -> Result<(), Error> {
    let scored_day = day(10)?;
    let deeds = [deed(1, scored_day)];
    let marks = Marks::from([mark(1, scored_day, half()?)]);
    let notes = [note(1, scored_day, ExcuseCredit::None, &[1])?];
    let day_notes = DayNotes::new();

    assert_eq!(earned(&deeds, &marks, &day_notes, &notes, scored_day), 0.25);
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &day_notes,
        deed_notes: &notes,
        calendar: CalendarSettings::default(),
    };
    assert!(day_has_any_note(&records, scored_day));
    assert!(!day_has_any_note(&records, day(11)?));
    Ok(())
}

#[test]
fn legacy_note_alone_counts_as_any_note() -> Result<(), Error> {
    let scored_day = day(10)?;
    let marks = Marks::new();
    let day_notes = DayNotes::from([(
        scored_day,
        DayNote::new("ill", ExcuseCredit::None, scored_day)?,
    )]);
    let records = OwnerRecords {
        deeds: &[],
        marks: &marks,
        day_notes: &day_notes,
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };

    assert!(day_has_any_note(&records, scored_day));
    Ok(())
}

// The note type refuses bad input instead of panicking.

#[test]
fn note_with_no_deeds_is_refused() -> Result<(), Error> {
    let on = day(10)?;

    assert_eq!(
        DeedNote::new(NoteId(1), on, "ill", ExcuseCredit::Half, Vec::new(), on),
        Err(Error::NoteCoversNoDeeds)
    );
    Ok(())
}

#[test]
fn note_with_no_text_and_no_credit_is_refused() -> Result<(), Error> {
    let on = day(10)?;

    assert_eq!(
        DeedNote::new(NoteId(1), on, "", ExcuseCredit::None, vec![DeedId(1)], on),
        Err(Error::EmptyDayNote)
    );
    assert!(DeedNote::new(NoteId(1), on, "", ExcuseCredit::Half, vec![DeedId(1)], on).is_ok());
    Ok(())
}

#[test]
fn repeated_deed_ids_are_kept_once() -> Result<(), Error> {
    let on = day(10)?;
    let note = DeedNote::new(
        NoteId(1),
        on,
        "ill",
        ExcuseCredit::Half,
        vec![DeedId(2), DeedId(1), DeedId(2)],
        on,
    )?;

    assert_eq!(note.deeds(), [DeedId(1), DeedId(2)]);
    Ok(())
}

#[test]
fn note_entered_three_days_late_is_late() -> Result<(), Error> {
    let on = day(10)?;
    let late = DeedNote::new(
        NoteId(1),
        on,
        "ill",
        ExcuseCredit::Half,
        vec![DeedId(1)],
        day(13)?,
    )?;

    assert!(late.is_late_for(on));
    assert!(!note(2, on, ExcuseCredit::Half, &[1])?.is_late_for(on));
    Ok(())
}

// The picker lists yellow deeds only.

fn records_for<'a>(
    deeds: &'a [Deed],
    marks: &'a Marks,
    day_notes: &'a DayNotes,
    deed_notes: &'a [DeedNote],
) -> OwnerRecords<'a> {
    OwnerRecords {
        deeds,
        marks,
        day_notes,
        deed_notes,
        calendar: CalendarSettings::default(),
    }
}

#[test]
fn picker_lists_only_partial_deeds_of_that_day() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [
        deed(1, on),
        deed(2, on),
        deed(3, on),
        deed(4, on),
        deed(5, on),
    ];
    let marks = Marks::from([
        mark(1, on, Mark::Done),
        mark(2, on, half()?),
        mark(3, on, Mark::Missed),
        // Deed 4 stays unmarked.
        mark(5, on, Mark::Partial(Fraction::from_ratio(9, 10)?)),
    ]);
    let day_notes = DayNotes::new();
    let records = records_for(&deeds, &marks, &day_notes, &[]);

    assert_eq!(yellow_deeds_on(&records, on), [DeedId(2), DeedId(5)]);
    Ok(())
}

#[test]
fn picker_lists_a_missed_then_caught_up_deed() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [deed(1, on)];
    // The owner first marked Missed, then caught up: the stored mark is the
    // latest one, so the deed shows yellow.
    let marks = Marks::from([mark(1, on, half()?)]);
    let day_notes = DayNotes::new();
    let records = records_for(&deeds, &marks, &day_notes, &[]);

    assert_eq!(yellow_deeds_on(&records, on), [DeedId(1)]);
    Ok(())
}

#[test]
fn picker_skips_a_yellow_deed_that_is_not_due() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [deed(1, day(11)?)];
    let marks = Marks::from([mark(1, on, half()?)]);
    let day_notes = DayNotes::new();
    let records = records_for(&deeds, &marks, &day_notes, &[]);

    assert!(yellow_deeds_on(&records, on).is_empty());
    Ok(())
}

// The prompt after a deed turns yellow.

#[test]
fn marking_yellow_on_a_day_with_a_note_prompts() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [deed(1, on), deed(2, on)];
    let marks = Marks::from([mark(2, on, half()?)]);
    let day_notes = DayNotes::new();
    let notes = [note(1, on, ExcuseCredit::Half, &[1])?];
    let records = records_for(&deeds, &marks, &day_notes, &notes);

    assert!(should_prompt_for_note(&records, DeedId(2), on));
    Ok(())
}

#[test]
fn marking_green_or_red_does_not_prompt() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [deed(1, on), deed(2, on), deed(3, on)];
    let marks = Marks::from([mark(2, on, Mark::Done), mark(3, on, Mark::Missed)]);
    let day_notes = DayNotes::new();
    let notes = [note(1, on, ExcuseCredit::Half, &[1])?];
    let records = records_for(&deeds, &marks, &day_notes, &notes);

    assert!(!should_prompt_for_note(&records, DeedId(2), on));
    assert!(!should_prompt_for_note(&records, DeedId(3), on));
    Ok(())
}

#[test]
fn no_prompt_when_day_has_only_a_legacy_note() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [deed(1, on)];
    let marks = Marks::from([mark(1, on, half()?)]);
    let day_notes = DayNotes::from([(on, DayNote::new("ill", ExcuseCredit::Half, on)?)]);
    let records = records_for(&deeds, &marks, &day_notes, &[]);

    assert!(!should_prompt_for_note(&records, DeedId(1), on));
    Ok(())
}

#[test]
fn no_prompt_when_deed_already_in_a_note() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [deed(1, on)];
    let marks = Marks::from([mark(1, on, half()?)]);
    let day_notes = DayNotes::new();
    let notes = [note(1, on, ExcuseCredit::Half, &[1])?];
    let records = records_for(&deeds, &marks, &day_notes, &notes);

    assert!(!should_prompt_for_note(&records, DeedId(1), on));
    Ok(())
}

#[test]
fn no_prompt_on_a_day_without_a_note() -> Result<(), Error> {
    let on = day(10)?;
    let deeds = [deed(1, on)];
    let marks = Marks::from([mark(1, on, half()?)]);
    let day_notes = DayNotes::new();
    let records = records_for(&deeds, &marks, &day_notes, &[]);

    assert!(!should_prompt_for_note(&records, DeedId(1), on));
    Ok(())
}
