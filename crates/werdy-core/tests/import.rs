//! Reading a pasted import of past history (#171, #499, decision 0075).

use std::collections::BTreeMap;

use werdy_core::{
    Amount, BadReason, DeedId, Error, IMPORT_MAX_BYTES, ImportDay, ImportDeed, ImportRefused,
    ImportValue, Mark, MarkEntry, WerdyDay, convert, normalise_name, read_import,
    read_import_daily, similar_deed,
};

fn day(month: u8, day: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, month, day)
}

fn deeds() -> Vec<ImportDeed> {
    vec![
        ImportDeed {
            id: DeedId(1),
            names: vec!["صلاة الفجر في جماعة".into(), "Fajr in congregation".into()],
            goal: None,
        },
        ImportDeed {
            id: DeedId(2),
            names: vec!["الاستغفار".into(), "Istighfar".into()],
            goal: Some(Amount::whole(100)),
        },
    ]
}

fn block(lines: &str) -> String {
    format!("Here is your record:\n```\nWERDY IMPORT 1\n{lines}\nEND\n```\nThanks")
}

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

fn always(_: DeedId, _: WerdyDay) -> bool {
    true
}

#[test]
fn a_mark_on_a_day_the_deed_is_not_due_is_a_bad_line() -> Result<(), Error> {
    let not_on_the_first = |id: DeedId, on: WerdyDay| -> bool {
        !(id == DeedId(2) && day(11, 1).is_ok_and(|first| first == on))
    };
    let text = block("2026-11-01 | Istighfar | 3\n2026-11-02 | Istighfar | 3");
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &not_on_the_first,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert_eq!(preview.fills.len(), 1);
    assert_eq!(preview.bad[0].reason, BadReason::NotDue);
    Ok(())
}

#[test]
fn reads_marks_for_known_deeds_in_either_language() -> Result<(), Error> {
    let text = block(
        "2026-11-01 | صلاة الفجر في جماعة | done\n\
         2026-11-01 | istighfar | 70\n\
         2026-11-02 | Fajr in congregation | missed",
    );
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(preview.found_block);
    assert_eq!(preview.fills.len(), 3);
    assert_eq!(preview.days.len(), 2);
    assert_eq!(preview.fills[1].deed, DeedId(2));
    assert_eq!(preview.fills[1].mark, Mark::Count(Amount::whole(70)));
    assert_eq!(preview.fills[2].mark, Mark::Missed);
    assert!(preview.bad.is_empty() && preview.unknown_names.is_empty());
    Ok(())
}

#[test]
fn names_match_without_diacritics_letter_forms_or_extra_spaces() {
    assert_eq!(
        normalise_name("  صَلاةُ   الفجر  في جَماعة "),
        normalise_name("صلاه الفجر في جماعه")
    );
    assert_eq!(normalise_name("إستغفار"), normalise_name("استغفار"));
    assert_eq!(
        normalise_name("FAJR  In Congregation"),
        "fajr in congregation"
    );
}

#[test]
fn converts_values_by_the_deed_goal() {
    assert_eq!(convert(ImportValue::Done, None), Some(Mark::Done));
    assert_eq!(
        convert(ImportValue::Done, Some(Amount::whole(100))),
        Some(Mark::Count(Amount::whole(100)))
    );
    assert_eq!(convert(ImportValue::Number(3), None), Some(Mark::Done));
    assert_eq!(convert(ImportValue::Number(0), None), Some(Mark::Missed));
    assert_eq!(
        convert(ImportValue::Number(0), Some(Amount::whole(100))),
        Some(Mark::Missed)
    );
    assert_eq!(
        convert(ImportValue::Partial, None),
        Some(Mark::partial_without_target())
    );
    assert_eq!(
        convert(ImportValue::Partial, Some(Amount::whole(100))),
        None
    );
    assert_eq!(convert(ImportValue::Blank, None), None);
}

#[test]
fn blanks_never_count_and_unknown_names_are_grouped() -> Result<(), Error> {
    let text = block(
        "2026-11-01 | صلاة الفجر في جماعة |\n\
         2026-11-01 | Tahajjud | done\n\
         2026-11-02 | tahajjud | done\n\
         2026-11-03 | Tahajjud |",
    );
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(preview.fills.is_empty());
    assert_eq!(
        preview.blanks, 2,
        "a blank counts under a known or an unknown name"
    );
    // Both spellings are one name, under the first one written (#501).
    assert_eq!(preview.unknown_names.get("Tahajjud"), Some(&2));
    assert_eq!(preview.unknown_names.get("tahajjud"), None);
    Ok(())
}

#[test]
fn lists_bad_lines_with_their_reason() -> Result<(), Error> {
    let text = block(
        "2026-11-01 | Istighfar\n\
         1 Nov | Istighfar | 3\n\
         2026-08-01 | Istighfar | 3\n\
         2026-12-15 | Istighfar | 3\n\
         2026-11-01 |  | done\n\
         2026-11-01 | Istighfar | lots\n\
         2026-11-01 | Istighfar | 3\n\
         2026-11-01 | الاستغفار | 4\n\
         2026-11-02 | Istighfar | partial",
    );
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    let reasons: Vec<BadReason> = preview.bad.iter().map(|bad| bad.reason).collect();
    assert_eq!(
        reasons,
        vec![
            BadReason::NotThreeFields,
            BadReason::NoDate,
            BadReason::OutsideWindow,
            BadReason::OutsideWindow,
            BadReason::NoDeed,
            BadReason::UnknownValue,
            BadReason::Twice,
            BadReason::PartialOnCount,
        ]
    );
    // The same deed on the same day under its Arabic name is the same deed,
    // so the second line is read as twice and only the first fills.
    assert_eq!(preview.fills.len(), 1);
    assert_eq!(preview.bad[0].line, 4);
    Ok(())
}

#[test]
fn the_same_day_and_deed_name_twice_is_a_bad_line() -> Result<(), Error> {
    let text = block("2026-11-01 | Istighfar | 3\n2026-11-01 | istighfar | 5");
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert_eq!(preview.fills.len(), 1);
    assert_eq!(preview.bad[0].reason, BadReason::Twice);
    Ok(())
}

#[test]
fn a_mark_already_in_werdy_is_a_conflict_unless_it_agrees() -> Result<(), Error> {
    let mut marks = Marks::new();
    marks.insert(
        (DeedId(1), day(11, 1)?),
        MarkEntry::new(Mark::Done, day(11, 1)?),
    );
    marks.insert(
        (DeedId(1), day(11, 2)?),
        MarkEntry::new(Mark::Done, day(11, 2)?),
    );
    let text = block(
        "2026-11-01 | Fajr in congregation | done\n\
         2026-11-02 | Fajr in congregation | missed",
    );
    let preview = read_import(
        &text,
        &deeds(),
        &marks,
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(preview.fills.is_empty());
    assert_eq!(preview.conflicts.len(), 1);
    assert_eq!(preview.conflicts[0].mine, Mark::Done);
    assert_eq!(preview.conflicts[0].imported, Mark::Missed);
    Ok(())
}

#[test]
fn reads_arabic_digits_and_ignores_text_outside_the_block() -> Result<(), Error> {
    let text = "WERDY IMPORT 1\n٢٠٢٦-١١-٠١ | Istighfar | ٤٠\nEND\n2026-11-02 | Istighfar | 9";
    let preview = read_import(
        text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert_eq!(preview.fills.len(), 1);
    assert_eq!(preview.fills[0].mark, Mark::Count(Amount::whole(40)));
    Ok(())
}

#[test]
fn text_with_no_block_reads_as_nothing_found() -> Result<(), Error> {
    let preview = read_import(
        "2026-11-01 | Istighfar | 3",
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(!preview.found_block);
    assert!(preview.fills.is_empty());
    Ok(())
}

#[test]
fn refuses_text_over_the_limits() -> Result<(), Error> {
    let big = "x".repeat(IMPORT_MAX_BYTES + 1);
    assert_eq!(
        read_import(
            &big,
            &deeds(),
            &Marks::new(),
            (day(9, 20)?, day(12, 15)?),
            &always
        ),
        Err(ImportRefused::TooLarge)
    );
    let many = "\n".repeat(20_001);
    assert_eq!(
        read_import(
            &many,
            &deeds(),
            &Marks::new(),
            (day(9, 20)?, day(12, 15)?),
            &always
        ),
        Err(ImportRefused::TooManyLines)
    );
    Ok(())
}

fn witr() -> Vec<ImportDeed> {
    let mut list = deeds();
    list.push(ImportDeed {
        id: DeedId(3),
        names: vec!["ركعتان قيام".into(), "Two rakahs of qiyam".into()],
        goal: None,
    });
    list.push(ImportDeed {
        id: DeedId(4),
        names: vec!["الوتر".into(), "Witr".into()],
        goal: None,
    });
    list
}

#[test]
fn a_typo_or_a_longer_name_points_to_the_deed_it_likely_means() {
    let list = witr();
    assert_eq!(similar_deed("ركعتين قيام", &list), Some(DeedId(3)));
    assert_eq!(similar_deed("Istighfaar", &list), Some(DeedId(2)));
    assert_eq!(similar_deed("صلاة الوتر", &list), Some(DeedId(4)));
    assert_eq!(similar_deed("Witr prayer", &list), Some(DeedId(4)));
}

#[test]
fn a_different_deed_or_a_tie_points_nowhere() {
    let list = witr();
    assert_eq!(similar_deed("صيام الاثنين", &list), None);
    assert_eq!(similar_deed("Duha", &list), None);
    assert_eq!(similar_deed("ab", &list), None, "too short to judge");
    let twins = vec![
        ImportDeed {
            id: DeedId(1),
            names: vec!["Witr one".into()],
            goal: None,
        },
        ImportDeed {
            id: DeedId(2),
            names: vec!["Witr two".into()],
            goal: None,
        },
    ];
    assert_eq!(similar_deed("Witr", &twins), None);
}

#[test]
fn the_preview_lists_lookalikes_and_the_largest_number_per_unknown_name() -> Result<(), Error> {
    let text = block(
        "2026-11-01 | ركعتين قيام | done\n2026-11-01 | Duha | 4\n2026-11-02 | duha | 6\n2026-11-03 | Duha |",
    );
    let preview = read_import(
        &text,
        &witr(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert_eq!(
        preview.unknown_names.get("Duha"),
        Some(&2),
        "one name in any case"
    );
    assert_eq!(preview.unknown_numbers.get("Duha"), Some(&6));
    assert_eq!(preview.similar.get("ركعتين قيام"), Some(&DeedId(3)));
    assert!(!preview.similar.contains_key("Duha"));
    Ok(())
}

#[test]
fn each_day_reads_with_the_goal_it_had_that_day() -> Result<(), Error> {
    // Istighfar had no count goal in November and a goal of 100 from
    // 1 December.
    let december = day(12, 1)?;
    let goal_on = |_: DeedId, on: WerdyDay| {
        Some(ImportDay {
            goal: (on >= december).then_some(Amount::whole(100)),
            once_a_week: false,
        })
    };
    let text = block("2026-11-20 | Istighfar | done\n2026-12-02 | Istighfar | done");
    let preview = read_import_daily(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &goal_on,
    )
    .map_err(|_| Error::InvalidDate)?;
    let marks: Vec<Mark> = preview.fills.iter().map(|fill| fill.mark).collect();
    assert_eq!(marks, vec![Mark::Done, Mark::Count(Amount::whole(100))]);
    Ok(())
}

#[test]
fn a_name_two_deeds_share_is_left_out_for_review() -> Result<(), Error> {
    let mut deeds = deeds();
    deeds.push(ImportDeed {
        id: DeedId(3),
        names: vec!["Istighfar".into()],
        goal: None,
    });
    // One deed may go by the same name twice; that is not a clash.
    deeds[0].names.push("fajr  in congregation".into());
    let text = block("2026-11-01 | Istighfar | 3\n2026-11-01 | Fajr in congregation | done");
    let preview = read_import(
        &text,
        &deeds,
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert_eq!(preview.bad.len(), 1);
    assert_eq!(preview.bad[0].reason, BadReason::SameName);
    assert!(preview.unknown_names.is_empty());
    assert_eq!(preview.fills.len(), 1);
    assert_eq!(preview.fills[0].deed, DeedId(1));
    Ok(())
}

#[test]
fn invisible_direction_marks_do_not_stop_a_line_from_reading() -> Result<(), Error> {
    let text = block(
        "\u{200f}2026-11-01 | \u{2068}الاستغفار\u{2069} | 100\u{200f}\n2026-11-02 | صلاة الفجر في جماعة\u{200e} | done\u{061c}",
    );
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &always,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(preview.bad.is_empty(), "{:?}", preview.bad);
    assert!(preview.unknown_names.is_empty());
    assert_eq!(preview.fills.len(), 2);
    assert_eq!(
        normalise_name("\u{200f}الاستغفار"),
        normalise_name("الاستغفار")
    );
    Ok(())
}

#[test]
fn a_once_a_week_deed_takes_its_best_line_each_week() -> Result<(), Error> {
    // Istighfar is once a week with a count goal; 2026-12-05 is a Saturday.
    let weekly = |_: DeedId, _: WerdyDay| {
        Some(ImportDay {
            goal: Some(Amount::whole(100)),
            once_a_week: true,
        })
    };
    let text = block(
        "2026-12-06 | Istighfar | partial\n\
         2026-12-08 | Istighfar | 30\n\
         2026-12-09 | Istighfar | 40\n\
         2026-12-12 | Istighfar | 50",
    );
    let preview = read_import_daily(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &weekly,
    )
    .map_err(|_| Error::InvalidDate)?;
    let filled: Vec<(WerdyDay, Mark)> = preview
        .fills
        .iter()
        .map(|fill| (fill.day, fill.mark))
        .collect();
    assert_eq!(
        filled,
        vec![
            (day(12, 9)?, Mark::Count(Amount::whole(40))),
            (day(12, 12)?, Mark::Count(Amount::whole(50)))
        ],
        "the best line of the week wins, and the next week starts on Saturday"
    );
    let bad: Vec<(usize, BadReason)> = preview
        .bad
        .iter()
        .map(|bad| (bad.line, bad.reason))
        .collect();
    assert_eq!(
        bad,
        vec![(4, BadReason::PartialOnCount), (5, BadReason::WeekTaken)]
    );
    Ok(())
}

#[test]
fn many_unknown_names_and_a_huge_one_read_quickly() -> Result<(), Error> {
    // An AI reply that puts a note in the deed field: a different short
    // name on every line, and one name of about 400 KB.
    let mut lines: Vec<String> = (0..19_000)
        .map(|number| format!("2026-11-01 | n{number} | done"))
        .collect();
    lines.push(format!("2026-11-02 | {} | done", "a note ".repeat(60_000)));
    let text = block(&lines.join("\n"));
    let started = std::time::Instant::now();
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &|_, _| true,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert_eq!(preview.unknown_names.len(), 19_001);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
    Ok(())
}

#[test]
fn a_deed_name_with_a_bar_reads_and_a_signed_number_does_not() -> Result<(), Error> {
    let mut deeds = deeds();
    deeds.push(ImportDeed {
        id: DeedId(9),
        names: vec!["Quran | 1 page".into()],
        goal: None,
    });
    let text = block(
        "2026-11-02 | Quran | 1 page | done\n2026-11-02 | Istighfar | +5\n2026-11-03 | Istighfar",
    );
    let preview = read_import(
        &text,
        &deeds,
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &|_, _| true,
    )
    .map_err(|_| Error::InvalidDate)?;
    let filled: Vec<DeedId> = preview.fills.iter().map(|fill| fill.deed).collect();
    assert_eq!(filled, vec![DeedId(9)]);
    let reasons: Vec<BadReason> = preview.bad.iter().map(|bad| bad.reason).collect();
    assert_eq!(
        reasons,
        vec![BadReason::UnknownValue, BadReason::NotThreeFields]
    );
    Ok(())
}

#[test]
fn a_weekly_done_beats_a_missed_in_any_line_order() -> Result<(), Error> {
    let weekly = |_: DeedId, _: WerdyDay| {
        Some(ImportDay {
            goal: None,
            once_a_week: true,
        })
    };
    // 2026-11-07 is a Saturday and 2026-11-13 the Friday of that week.
    for lines in [
        "2026-11-07 | Istighfar | missed\n2026-11-13 | Istighfar | done",
        "2026-11-13 | Istighfar | done\n2026-11-07 | Istighfar | missed",
    ] {
        let preview = read_import_daily(
            &block(lines),
            &deeds(),
            &Marks::new(),
            (day(9, 20)?, day(12, 15)?),
            &weekly,
        )
        .map_err(|_| Error::InvalidDate)?;
        let filled: Vec<(WerdyDay, Mark)> = preview
            .fills
            .iter()
            .map(|fill| (fill.day, fill.mark))
            .collect();
        assert_eq!(filled, vec![(day(11, 13)?, Mark::Done)]);
        let reasons: Vec<BadReason> = preview.bad.iter().map(|bad| bad.reason).collect();
        assert_eq!(reasons, vec![BadReason::WeekTaken]);
    }
    Ok(())
}

#[test]
fn a_weekly_tie_keeps_the_earlier_day_in_any_line_order() -> Result<(), Error> {
    let weekly = |_: DeedId, _: WerdyDay| {
        Some(ImportDay {
            goal: None,
            once_a_week: true,
        })
    };
    // 2026-11-03 and 2026-11-04 fall in the week that starts on Saturday
    // 2026-10-31, and the later day comes first in the paste.
    let preview = read_import_daily(
        &block("2026-11-04 | Istighfar | done\n2026-11-03 | Istighfar | done"),
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &weekly,
    )
    .map_err(|_| Error::InvalidDate)?;
    let filled: Vec<(WerdyDay, Mark)> = preview
        .fills
        .iter()
        .map(|fill| (fill.day, fill.mark))
        .collect();
    assert_eq!(filled, vec![(day(11, 3)?, Mark::Done)]);
    let bad: Vec<(usize, BadReason)> = preview
        .bad
        .iter()
        .map(|bad| (bad.line, bad.reason))
        .collect();
    assert_eq!(bad, vec![(4, BadReason::WeekTaken)]);
    Ok(())
}

#[test]
fn a_weekly_best_line_compares_counts_exactly() -> Result<(), Error> {
    // Two counts whose shares of the day's goal round to the same float:
    // 4294967293 of 4294967294 on 2026-11-07, and 4294967294 of 4294967295
    // on 2026-11-08, which is a little more.
    let saturday = day(11, 7)?;
    let weekly = |_: DeedId, on: WerdyDay| {
        let goal = if on == saturday {
            u32::MAX - 1
        } else {
            u32::MAX
        };
        Some(ImportDay {
            goal: Some(Amount::whole(goal)),
            once_a_week: true,
        })
    };
    let preview = read_import_daily(
        &block("2026-11-07 | Istighfar | 4294967293\n2026-11-08 | Istighfar | 4294967294"),
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &weekly,
    )
    .map_err(|_| Error::InvalidDate)?;
    let filled: Vec<(WerdyDay, Mark)> = preview
        .fills
        .iter()
        .map(|fill| (fill.day, fill.mark))
        .collect();
    assert_eq!(
        filled,
        vec![(day(11, 8)?, Mark::Count(Amount::whole(u32::MAX - 1)))]
    );
    let bad: Vec<(usize, BadReason)> = preview
        .bad
        .iter()
        .map(|bad| (bad.line, bad.reason))
        .collect();
    assert_eq!(bad, vec![(4, BadReason::WeekTaken)]);
    Ok(())
}

#[test]
fn a_refused_line_does_not_keep_a_later_good_one_out() -> Result<(), Error> {
    // Istighfar counts toward a goal here, so partial is refused.
    let counted = |_: DeedId, _: WerdyDay| {
        Some(ImportDay {
            goal: Some(Amount::whole(100)),
            once_a_week: false,
        })
    };
    let text = block(
        "2026-11-03 | Istighfar | partial\n2026-11-03 | Istighfar | 60\n2026-11-04 | Istighfar |\n2026-11-04 | Istighfar | 70",
    );
    let preview = read_import_daily(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &counted,
    )
    .map_err(|_| Error::InvalidDate)?;
    let filled: Vec<Mark> = preview.fills.iter().map(|fill| fill.mark).collect();
    assert_eq!(
        filled,
        vec![
            Mark::Count(Amount::whole(60)),
            Mark::Count(Amount::whole(70))
        ]
    );
    let reasons: Vec<BadReason> = preview.bad.iter().map(|bad| bad.reason).collect();
    assert_eq!(reasons, vec![BadReason::PartialOnCount]);
    Ok(())
}

#[test]
fn a_blank_under_an_unknown_name_does_not_keep_a_later_line_out() -> Result<(), Error> {
    let text = block("2026-12-01 | Duha |\n2026-12-01 | Duha | done");
    let preview = read_import(
        &text,
        &deeds(),
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &|_, _| true,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(preview.bad.is_empty());
    assert_eq!(preview.unknown_names.get("Duha"), Some(&1));
    assert_eq!(preview.blanks, 1);
    Ok(())
}

#[test]
fn a_typed_zero_and_an_imported_missed_agree() -> Result<(), Error> {
    let mut marks = Marks::new();
    let on = day(12, 3)?;
    marks.insert(
        (DeedId(2), on),
        MarkEntry::new(Mark::Count(Amount::whole(0)), on),
    );
    let text = block("2026-12-03 | Istighfar | missed");
    let preview = read_import(
        &text,
        &deeds(),
        &marks,
        (day(9, 20)?, day(12, 15)?),
        &|_, _| true,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(preview.conflicts.is_empty());
    assert!(preview.fills.is_empty());
    Ok(())
}

#[test]
fn a_blank_under_a_shared_name_is_only_a_blank() -> Result<(), Error> {
    let mut deeds = deeds();
    deeds.push(ImportDeed {
        id: DeedId(3),
        names: vec!["Istighfar".into()],
        goal: None,
    });
    let text = block("2026-12-03 | Istighfar |");
    let preview = read_import(
        &text,
        &deeds,
        &Marks::new(),
        (day(9, 20)?, day(12, 15)?),
        &|_, _| true,
    )
    .map_err(|_| Error::InvalidDate)?;
    assert!(preview.bad.is_empty());
    assert_eq!(preview.blanks, 1);
    Ok(())
}
