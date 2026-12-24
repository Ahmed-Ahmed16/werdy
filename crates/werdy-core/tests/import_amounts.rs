//! Reading amounts such as 20.5 from a pasted import (#530).

use std::collections::BTreeMap;

use werdy_core::{
    Amount, BadReason, DeedId, Error, ImportDay, ImportDeed, ImportPreview, Mark, MarkEntry,
    WerdyDay, read_import_amounts, read_import_daily,
};

fn amount(hundredths: u64) -> Amount {
    Amount::from_hundredths(hundredths).unwrap_or_else(|| unreachable!())
}

fn day(day: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 11, day)
}

fn deed(id: u64, name: &str, goal: Option<u32>) -> ImportDeed {
    ImportDeed {
        id: DeedId(id),
        names: vec![name.to_owned()],
        goal: goal.map(Amount::whole),
    }
}

/// A yes or no deed, a pages deed and a times deed.
fn deeds() -> Vec<ImportDeed> {
    vec![
        deed(1, "Fajr", None),
        deed(2, "Reading", Some(20)),
        deed(3, "Istighfar", Some(100)),
    ]
}

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

fn rule(id: DeedId, _: WerdyDay) -> Option<ImportDay> {
    let goal = deeds().into_iter().find(|deed| deed.id == id)?.goal;
    Some(ImportDay {
        goal,
        once_a_week: false,
    })
}

/// Only the reading deed counts in a unit with decimals.
fn takes_fraction(id: DeedId, _: WerdyDay) -> bool {
    id == DeedId(2)
}

fn block(lines: &str) -> String {
    format!("WERDY IMPORT 1\n{lines}\nEND")
}

fn read(lines: &str, marks: &Marks) -> Result<ImportPreview, Error> {
    read_import_amounts(
        &block(lines),
        &deeds(),
        marks,
        (day(1)?, day(30)?),
        &rule,
        &takes_fraction,
    )
    .map_err(|_| Error::InvalidDate)
}

fn marks(preview: &ImportPreview) -> Vec<Mark> {
    preview.fills.iter().map(|fill| fill.mark).collect()
}

fn reasons(preview: &ImportPreview) -> Vec<BadReason> {
    preview.bad.iter().map(|bad| bad.reason).collect()
}

#[test]
fn a_pages_deed_reads_a_decimal_in_any_digit_set() -> Result<(), Error> {
    let preview = read(
        "2026-11-01 | Reading | 20.5\n\
         2026-11-02 | Reading | ٢٠٫٥\n\
         2026-11-03 | Reading | ۲۰,۵\n\
         2026-11-04 | Reading | .5\n\
         2026-11-05 | Reading | 20.0",
        &Marks::new(),
    )?;
    let count = |hundredths| Mark::Count(amount(hundredths));
    assert_eq!(
        marks(&preview),
        [
            count(2050),
            count(2050),
            count(2050),
            count(50),
            count(2000)
        ]
    );
    assert_eq!(reasons(&preview), []);
    Ok(())
}

#[test]
fn a_fraction_fits_only_a_unit_that_takes_it() -> Result<(), Error> {
    let preview = read(
        "2026-11-01 | Istighfar | 0.5\n\
         2026-11-02 | Istighfar | 33.0\n\
         2026-11-03 | Fajr | 0.5\n\
         2026-11-04 | Reading | 1,000\n\
         2026-11-05 | Reading | 1.2.3",
        &Marks::new(),
    )?;
    // A yes or no deed reads any number above 0 as done.
    assert_eq!(
        marks(&preview),
        [Mark::Count(Amount::whole(33)), Mark::Done]
    );
    assert_eq!(
        reasons(&preview),
        [
            BadReason::NotWhole,
            BadReason::UnknownValue,
            BadReason::UnknownValue
        ]
    );
    Ok(())
}

#[test]
fn decimals_are_compared_exactly_with_the_marks_already_there() -> Result<(), Error> {
    let entry = |hundredths, on| {
        day(on).map(|on| {
            let mark = MarkEntry::new(Mark::Count(amount(hundredths)), on);
            ((DeedId(2), on), mark)
        })
    };
    let held = Marks::from([entry(2050, 1)?, entry(2000, 2)?]);
    let preview = read(
        "2026-11-01 | Reading | 20.50\n2026-11-02 | Reading | 20.5",
        &held,
    )?;
    assert_eq!(marks(&preview), []);
    assert_eq!(preview.conflicts.len(), 1);
    assert_eq!(preview.conflicts[0].imported, Mark::Count(amount(2050)));
    Ok(())
}

#[test]
fn an_unknown_name_with_a_fraction_hints_a_goal_of_its_largest_number() -> Result<(), Error> {
    let preview = read(
        "2026-11-01 | Hifz | 0.5\n\
         2026-11-02 | Hifz | 2\n\
         2026-11-01 | Tafsir | 1.5\n\
         2026-11-01 | Witr | 3",
        &Marks::new(),
    )?;
    assert_eq!(preview.fraction_goal("Hifz"), Some(Amount::whole(2)));
    assert_eq!(preview.fraction_goal("Tafsir"), Some(amount(150)));
    assert_eq!(preview.fraction_goal("Witr"), None);
    Ok(())
}

#[test]
fn whole_number_reading_still_refuses_a_decimal() -> Result<(), Error> {
    let text = block("2026-11-01 | Reading | 20.5\n2026-11-01 | Hifz | 0.5");
    let preview = read_import_daily(&text, &deeds(), &Marks::new(), (day(1)?, day(30)?), &rule)
        .map_err(|_| Error::InvalidDate)?;
    assert_eq!(
        reasons(&preview),
        [BadReason::UnknownValue, BadReason::UnknownValue]
    );
    Ok(())
}
