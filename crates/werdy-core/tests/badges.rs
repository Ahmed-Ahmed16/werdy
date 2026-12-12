//! Badge rules from decision 0068 (#426, #430), spec list items 8 to 10.

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{
    BADGES, Badge, BadgeRule, CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Error,
    Fraction, HijriOffset, Mark, MarkEntry, OwnerRecords, PrayerSource, Schedule, SlotKey, Weekday,
    WerdyDay, badges,
};

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

const FILLERS: u64 = 5;
const PRAYERS: [&str; 5] = ["fajr", "dhuhr", "asr", "maghrib", "isha"];
/// Congregation deeds are 101 to 105, in the order of `PRAYERS`.
const CONGREGATION: u64 = 101;
/// Jumuah, the Friday congregation deed for dhuhr.
const JUMUAH: u64 = 200;

fn day(year: i32, month: u8, number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(year, month, number)
}

fn deed(id: u64, created_on: WerdyDay, schedule: Schedule, slot: &str) -> Deed {
    Deed::new(
        DeedId(id),
        created_on,
        DeedRule {
            schedule,
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new(slot),
        },
    )
}

fn days_from(first: WerdyDay, count: usize) -> Result<Vec<WerdyDay>, Error> {
    let mut list = Vec::with_capacity(count);
    let mut on = first;
    for _ in 0..count {
        list.push(on);
        on = on.next()?;
    }
    Ok(list)
}

struct Book {
    deeds: Vec<Deed>,
    marks: Marks,
}

impl Book {
    /// Five filler deeds due every day from `created_on`.
    fn new(created_on: WerdyDay) -> Self {
        Self {
            deeds: (1..=FILLERS)
                .map(|id| deed(id, created_on, Schedule::EveryDay, "any_time"))
                .collect(),
            marks: Marks::new(),
        }
    }

    /// Adds the five congregation deeds, every day from `created_on`.
    fn with_congregation(mut self, created_on: WerdyDay) -> Self {
        for (offset, slot) in (0..).zip(PRAYERS) {
            self.deeds.push(deed(
                CONGREGATION + offset,
                created_on,
                Schedule::EveryDay,
                slot,
            ));
        }
        self
    }

    fn mark(&mut self, id: u64, on: WerdyDay, mark: Mark) {
        self.marks
            .insert((DeedId(id), on), MarkEntry::new(mark, on));
    }

    /// Marks every due deed Done on each day, so each day counts.
    fn count_days(&mut self, list: &[WerdyDay]) {
        for on in list {
            let due: Vec<_> = self
                .deeds
                .iter()
                .filter(|deed| deed.is_due_on(*on, &CalendarSettings::default(), &self.marks))
                .map(|deed| deed.id)
                .collect();
            for id in due {
                self.marks
                    .insert((id, *on), MarkEntry::new(Mark::Done, *on));
            }
        }
    }

    fn records(&self) -> OwnerRecords<'_> {
        OwnerRecords {
            deeds: &self.deeds,
            marks: &self.marks,
            day_notes: &EMPTY_NOTES,
            deed_notes: &[],
            calendar: CalendarSettings::default(),
        }
    }
}

static EMPTY_NOTES: BTreeMap<WerdyDay, werdy_core::DayNote> = BTreeMap::new();

fn sources() -> Vec<PrayerSource> {
    (0..)
        .zip(PRAYERS)
        .map(|(offset, slot)| PrayerSource {
            prayer: SlotKey::new(slot),
            congregation: if slot == "dhuhr" {
                vec![DeedId(CONGREGATION + offset), DeedId(JUMUAH)]
            } else {
                vec![DeedId(CONGREGATION + offset)]
            },
            binary_congregation: (slot == "dhuhr").then_some(DeedId(JUMUAH)),
            on_time: None,
        })
        .collect()
}

fn find<'a>(list: &'a [Badge], id: &str) -> Result<&'a Badge, String> {
    list.iter()
        .find(|badge| badge.kind.id == id)
        .ok_or_else(|| format!("no badge {id}"))
}

#[test]
fn the_badge_table_lists_eight_badges_with_unique_ids() {
    let ids: BTreeSet<_> = BADGES.iter().map(|kind| kind.id).collect();
    assert_eq!(BADGES.len(), 8);
    assert_eq!(ids.len(), BADGES.len());
    let records: Vec<_> = BADGES
        .iter()
        .filter_map(|kind| match kind.rule {
            BadgeRule::Record(days) => Some(days),
            _ => None,
        })
        .collect();
    assert_eq!(records, vec![3, 7, 30, 100, 365]);
}

#[test]
fn record_badges_follow_the_best_streak_with_the_day_each_was_reached()
-> Result<(), Box<dyn std::error::Error>> {
    let first = day(2026, 10, 1)?;
    let mut book = Book::new(first);
    let week = days_from(first, 7)?;
    book.count_days(&week);
    let today = day(2026, 10, 20)?;
    let list = badges(&book.records(), today, &sources());

    let three = find(&list, "record-3")?;
    assert_eq!(three.earned_on, Some(day(2026, 10, 3)?));
    assert_eq!((three.have, three.need), (3, 3));
    let seven = find(&list, "record-7")?;
    assert_eq!(seven.earned_on, Some(day(2026, 10, 7)?));
    let thirty = find(&list, "record-30")?;
    assert_eq!(thirty.earned_on, None);
    assert_eq!(
        (thirty.have, thirty.need),
        (7, 30),
        "the best streak, not the broken run"
    );
    Ok(())
}

#[test]
fn a_record_badge_can_be_reached_today() -> Result<(), Box<dyn std::error::Error>> {
    let first = day(2026, 10, 1)?;
    let mut book = Book::new(first);
    book.count_days(&days_from(first, 3)?);
    let today = day(2026, 10, 3)?;
    let list = badges(&book.records(), today, &sources());
    assert_eq!(find(&list, "record-3")?.earned_on, Some(today));

    book.marks.retain(|(_, on), _| *on != today);
    let list = badges(&book.records(), today, &sources());
    let three = find(&list, "record-3")?;
    assert_eq!(
        three.earned_on, None,
        "today in progress does not count yet"
    );
    assert_eq!(three.have, 2);
    Ok(())
}

/// The first werdy day of Ramadan 1448 in the default Hijri calendar.
fn ramadan_1448() -> Result<(WerdyDay, usize), Error> {
    let mut on = day(2027, 1, 1)?;
    loop {
        let date = on.hijri(HijriOffset::default())?;
        if date.month == 9 && date.day == 1 {
            let length = werdy_core::HijriDate::month_length(date.year, 9)?;
            return Ok((on, usize::from(length)));
        }
        on = on.next()?;
    }
}

#[test]
fn every_counted_day_of_ramadan_earns_the_ramadan_badge() -> Result<(), Box<dyn std::error::Error>>
{
    let (start, length) = ramadan_1448()?;
    let mut book = Book::new(start);
    let month = days_from(start, length)?;
    book.count_days(&month);
    let last = *month.last().ok_or("empty month")?;
    let list = badges(&book.records(), last.next()?.next()?, &sources());

    let ramadan = find(&list, "ramadan")?;
    assert_eq!(ramadan.earned_on, Some(last));
    assert_eq!((ramadan.have, ramadan.need), (length, length));
    Ok(())
}

/// The owner moves the Hijri date a day forward near the end, so this
/// Ramadan has 29 days and never reaches a day 30.
#[test]
fn a_ramadan_cut_to_29_days_by_the_offset_still_earns_it() -> Result<(), Box<dyn std::error::Error>>
{
    let (start, _) = ramadan_1448()?;
    let mut book = Book::new(start);
    let month = days_from(start, 29)?;
    book.count_days(&month);
    let last = *month.last().ok_or("empty month")?;
    let mut calendar = CalendarSettings::default();
    calendar.change_offset(last.next()?, HijriOffset::new(1)?)?;
    assert_eq!(
        last.next()?.hijri(calendar.offset_on(last.next()?))?.month,
        10
    );
    let records = OwnerRecords {
        calendar,
        ..book.records()
    };
    for today in [last.next()?, last.next()?.next()?] {
        let list = badges(&records, today, &sources());
        let ramadan = find(&list, "ramadan")?;
        assert_eq!(ramadan.earned_on, Some(last), "today {today:?}");
        assert_eq!((ramadan.have, ramadan.need), (29, 29));
    }
    Ok(())
}

/// The first day of Ramadan is kept by a note with credit and its marks were
/// cleared, so the first mark is on day 2. The month still counts in full.
#[test]
fn a_first_ramadan_day_kept_by_a_note_alone_still_earns_it()
-> Result<(), Box<dyn std::error::Error>> {
    let (start, length) = ramadan_1448()?;
    let mut book = Book::new(start);
    let month = days_from(start, length)?;
    book.count_days(month.get(1..).ok_or("short month")?);
    let mut day_notes = BTreeMap::new();
    day_notes.insert(
        start,
        werdy_core::DayNote::new("", werdy_core::ExcuseCredit::Full, start)?,
    );
    let records = OwnerRecords {
        day_notes: &day_notes,
        ..book.records()
    };
    let last = *month.last().ok_or("empty month")?;
    let list = badges(&records, last.next()?.next()?, &sources());

    let ramadan = find(&list, "ramadan")?;
    assert_eq!(ramadan.earned_on, Some(last));
    Ok(())
}

#[test]
fn a_grace_day_inside_ramadan_does_not_earn_it() -> Result<(), Box<dyn std::error::Error>> {
    let (start, length) = ramadan_1448()?;
    let mut book = Book::new(start);
    let mut month = days_from(start, length)?;
    month.remove(10);
    book.count_days(&month);
    let after = month.last().ok_or("empty month")?.next()?;
    let records = book.records();

    let summary = werdy_core::streak(&records, after);
    assert_eq!(
        summary.best,
        length - 1,
        "the streak survives on its grace day"
    );
    let list = badges(&records, after, &sources());
    assert_eq!(find(&list, "ramadan")?.earned_on, None);
    Ok(())
}

/// The owner keeps no deed on Fridays, so each Friday of Ramadan has nothing
/// due. Those days are skipped, as the streak skips them, and the month
/// still counts.
#[test]
fn ramadan_days_with_nothing_due_do_not_break_the_month() -> Result<(), Box<dyn std::error::Error>>
{
    let (start, length) = ramadan_1448()?;
    let mut book = Book::new(start);
    for filler in &mut book.deeds {
        let no_friday = Schedule::EveryDay
            .without_weekday(Weekday::Friday)
            .ok_or("no schedule left")?;
        *filler = deed(filler.id.0, start, no_friday, "any_time");
    }
    let month = days_from(start, length)?;
    book.count_days(&month);
    let last = *month.last().ok_or("empty month")?;
    let list = badges(&book.records(), last.next()?.next()?, &sources());

    assert_eq!(find(&list, "ramadan")?.earned_on, Some(last));
    Ok(())
}

/// The owner moves the Hijri date a day back right after the plain month
/// ends, so their Ramadan gets one more day. The badge waits for that day.
#[test]
fn a_ramadan_made_longer_by_the_offset_waits_for_its_last_day()
-> Result<(), Box<dyn std::error::Error>> {
    let (start, length) = ramadan_1448()?;
    let month = days_from(start, length + 1)?;
    let extra = *month.last().ok_or("empty month")?;
    let mut calendar = CalendarSettings::default();
    calendar.change_offset(extra, HijriOffset::new(-1)?)?;
    assert_eq!(extra.hijri(calendar.offset_on(extra))?.month, 9);

    let mut book = Book::new(start);
    book.count_days(month.get(..length).ok_or("short month")?);
    let today = extra.next()?.next()?;
    let missed = OwnerRecords {
        calendar: calendar.clone(),
        ..book.records()
    };
    let list = badges(&missed, today, &sources());
    assert_eq!(
        find(&list, "ramadan")?.earned_on,
        None,
        "its last day was missed"
    );

    book.count_days(&[extra]);
    let kept = OwnerRecords {
        calendar,
        ..book.records()
    };
    let list = badges(&kept, today, &sources());
    assert_eq!(find(&list, "ramadan")?.earned_on, Some(extra));
    Ok(())
}

/// The owner's offset is one day back when Ramadan starts and one day
/// forward near its end, so their Ramadan has 28 werdy days. Keeping all 28
/// earns it, and progress counts to 28.
#[test]
fn a_ramadan_of_28_days_after_an_offset_jump_earns_it() -> Result<(), Box<dyn std::error::Error>> {
    let (plain, length) = ramadan_1448()?;
    assert_eq!(length, 30, "the plain month has 30 days");
    let mut calendar = CalendarSettings::default();
    calendar.change_offset(plain.previous()?.previous()?, HijriOffset::new(-1)?)?;
    let jump = days_from(plain, 30)?[29];
    calendar.change_offset(jump, HijriOffset::new(1)?)?;
    let start = plain.next()?;
    assert_eq!(start.hijri(calendar.offset_on(start))?.day, 1);
    assert_eq!(jump.hijri(calendar.offset_on(jump))?.month, 10);

    let month = days_from(start, 28)?;
    let mut book = Book::new(start);
    book.count_days(&month);
    let records = OwnerRecords {
        calendar,
        ..book.records()
    };

    let midway = badges(&records, month[10], &sources());
    let ramadan = find(&midway, "ramadan")?;
    assert_eq!((ramadan.have, ramadan.need), (11, 28), "today is kept too");

    let blank = Book::new(start);
    let empty = OwnerRecords {
        calendar: records.calendar.clone(),
        ..blank.records()
    };
    let first_day = badges(&empty, start, &sources());
    let ramadan = find(&first_day, "ramadan")?;
    assert_eq!(
        (ramadan.have, ramadan.need),
        (0, 28),
        "the first day, not marked yet, shows the month's real length"
    );

    let last = *month.last().ok_or("empty month")?;
    let list = badges(&records, jump.next()?, &sources());
    let ramadan = find(&list, "ramadan")?;
    assert_eq!(ramadan.earned_on, Some(last));
    assert_eq!((ramadan.have, ramadan.need), (28, 28));
    Ok(())
}

/// An offset change on the first day of Ramadan makes that day Hijri day 2,
/// so the month has no day 1. Its 29 werdy days, all kept, still earn it.
#[test]
fn a_ramadan_that_starts_on_hijri_day_2_earns_it() -> Result<(), Box<dyn std::error::Error>> {
    let (plain, length) = ramadan_1448()?;
    assert_eq!(length, 30, "the plain month has 30 days");
    let mut calendar = CalendarSettings::default();
    calendar.change_offset(plain, HijriOffset::new(1)?)?;
    assert_eq!(plain.hijri(calendar.offset_on(plain))?.day, 2);
    assert_eq!(
        plain
            .previous()?
            .hijri(calendar.offset_on(plain.previous()?))?
            .month,
        8
    );

    let month = days_from(plain, 29)?;
    let after = month.last().ok_or("empty month")?.next()?;
    assert_eq!(after.hijri(calendar.offset_on(after))?.month, 10);
    let mut book = Book::new(plain);
    book.count_days(&month);
    let records = OwnerRecords {
        calendar,
        ..book.records()
    };
    let list = badges(&records, after, &sources());
    let ramadan = find(&list, "ramadan")?;
    assert_eq!(ramadan.earned_on, month.last().copied());
    assert_eq!((ramadan.have, ramadan.need), (29, 29));
    Ok(())
}

/// The offset adds a 31st day, and that day is today and not yet kept. The
/// progress shows 30 of 31, and the badge waits.
#[test]
fn a_31_day_ramadan_with_its_last_day_open_shows_30_of_31() -> Result<(), Box<dyn std::error::Error>>
{
    let (start, length) = ramadan_1448()?;
    let month = days_from(start, length + 1)?;
    let extra = *month.last().ok_or("empty month")?;
    let mut calendar = CalendarSettings::default();
    calendar.change_offset(extra, HijriOffset::new(-1)?)?;

    let mut book = Book::new(start);
    book.count_days(month.get(..length).ok_or("short month")?);
    let records = OwnerRecords {
        calendar,
        ..book.records()
    };
    let list = badges(&records, extra, &sources());
    let ramadan = find(&list, "ramadan")?;
    assert_eq!(ramadan.earned_on, None);
    assert_eq!((ramadan.have, ramadan.need), (30, 31));
    Ok(())
}

/// The last day of Ramadan has nothing due and is today. The month is
/// already whole today.
#[test]
fn a_last_ramadan_day_with_nothing_due_earns_it_today() -> Result<(), Box<dyn std::error::Error>> {
    let (start, length) = ramadan_1448()?;
    let month = days_from(start, length)?;
    let last = *month.last().ok_or("empty month")?;
    let mut book = Book::new(start);
    let skip = Schedule::EveryDay
        .without_weekday(last.weekday())
        .ok_or("no schedule left")?;
    for filler in &mut book.deeds {
        *filler = deed(filler.id.0, start, skip.clone(), "any_time");
    }
    book.count_days(&month);
    let list = badges(&book.records(), last, &sources());
    assert_eq!(find(&list, "ramadan")?.earned_on, Some(last));
    Ok(())
}

/// Every deed was ended before Ramadan, so nothing was due all month. A
/// month with nothing kept earns nothing.
#[test]
fn a_ramadan_with_nothing_due_at_all_does_not_earn_it() -> Result<(), Box<dyn std::error::Error>> {
    let (start, length) = ramadan_1448()?;
    let before = start.previous()?;
    let mut book = Book::new(before);
    book.count_days(&[before]);
    for filler in &mut book.deeds {
        filler.archive(start)?;
    }
    let after = days_from(start, length + 2)?;
    let today = *after.last().ok_or("empty")?;
    let list = badges(&book.records(), today, &sources());
    assert_eq!(find(&list, "ramadan")?.earned_on, None);
    Ok(())
}

#[test]
fn a_ramadan_joined_halfway_does_not_earn_it() -> Result<(), Box<dyn std::error::Error>> {
    let (start, length) = ramadan_1448()?;
    let mut book = Book::new(start);
    let month = days_from(start, length)?;
    book.count_days(&month[3..]);
    let after = month.last().ok_or("empty month")?.next()?;
    let list = badges(&book.records(), after, &sources());
    assert_eq!(find(&list, "ramadan")?.earned_on, None);
    Ok(())
}

#[test]
fn ramadan_progress_counts_the_days_kept_so_far() -> Result<(), Box<dyn std::error::Error>> {
    let (start, length) = ramadan_1448()?;
    let mut book = Book::new(start);
    let month = days_from(start, length)?;
    book.count_days(&month[..5]);
    let list = badges(&book.records(), month[5], &sources());
    let ramadan = find(&list, "ramadan")?;
    assert_eq!((ramadan.have, ramadan.need), (5, length));
    Ok(())
}

#[test]
fn fajr_in_congregation_counts_partial_and_breaks_on_alone()
-> Result<(), Box<dyn std::error::Error>> {
    let first = day(2026, 10, 1)?;
    let mut book = Book::new(first).with_congregation(first);
    let days = days_from(first, 45)?;
    for (index, on) in days.iter().enumerate() {
        let mark = match index {
            // Praying alone on a congregation deed is its Missed mark.
            4 => Mark::Missed,
            7 => Mark::Partial(Fraction::HALF),
            _ => Mark::Done,
        };
        book.mark(CONGREGATION, *on, mark);
    }
    let today = day(2026, 11, 30)?;
    let list = badges(&book.records(), today, &sources());
    let fajr = find(&list, "jamaah-fajr-40")?;
    // The run after the alone day starts on day 6 and reaches 40 on day 45.
    assert_eq!(fajr.earned_on, Some(days[44]));

    book.mark(CONGREGATION, days[30], Mark::Missed);
    let list = badges(&book.records(), today, &sources());
    let fajr = find(&list, "jamaah-fajr-40")?;
    assert_eq!(fajr.earned_on, None);
    assert_eq!(fajr.have, 0, "the run ended before today");
    assert_eq!(fajr.need, 40);
    Ok(())
}

#[test]
fn an_unmarked_congregation_deed_breaks_the_run() -> Result<(), Box<dyn std::error::Error>> {
    let first = day(2026, 10, 1)?;
    let mut book = Book::new(first).with_congregation(first);
    let days = days_from(first, 5)?;
    for on in &days {
        book.mark(CONGREGATION, *on, Mark::Done);
    }
    book.marks.remove(&(DeedId(CONGREGATION), days[2]));
    let list = badges(&book.records(), day(2026, 10, 6)?, &sources());
    assert_eq!(find(&list, "jamaah-fajr-40")?.have, 2);
    Ok(())
}

#[test]
fn all_five_in_congregation_for_seven_days_earns_the_badge_with_jumuah_on_friday()
-> Result<(), Box<dyn std::error::Error>> {
    let first = day(2026, 10, 1)?;
    let mut book = Book::new(first).with_congregation(first);
    // Dhuhr congregation is not due on Friday; Jumuah is.
    let not_friday: BTreeSet<Weekday> = [
        Weekday::Saturday,
        Weekday::Sunday,
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
    ]
    .into_iter()
    .collect();
    let dhuhr = CONGREGATION + 1;
    book.deeds.retain(|deed| deed.id != DeedId(dhuhr));
    book.deeds
        .push(deed(dhuhr, first, Schedule::Weekdays(not_friday), "dhuhr"));
    let friday: BTreeSet<Weekday> = [Weekday::Friday].into_iter().collect();
    book.deeds
        .push(deed(JUMUAH, first, Schedule::Weekdays(friday), "dhuhr"));

    let week = days_from(first, 7)?;
    book.count_days(&week);
    let today = day(2026, 10, 9)?;
    let list = badges(&book.records(), today, &sources());
    let five = find(&list, "jamaah-five-7")?;
    assert_eq!(five.earned_on, Some(week[6]));

    let jumuah_day = *week
        .iter()
        .find(|on| on.weekday() == Weekday::Friday)
        .ok_or("no Friday")?;
    book.mark(JUMUAH, jumuah_day, Mark::Missed);
    let list = badges(&book.records(), today, &sources());
    assert_eq!(find(&list, "jamaah-five-7")?.earned_on, None);
    Ok(())
}

#[test]
fn a_prayer_with_no_congregation_deed_due_breaks_all_five() -> Result<(), Box<dyn std::error::Error>>
{
    let first = day(2026, 10, 1)?;
    let mut book = Book::new(first).with_congregation(first);
    // Asr congregation is only added on the fourth day.
    let asr = CONGREGATION + 2;
    book.deeds.retain(|deed| deed.id != DeedId(asr));
    let days = days_from(first, 8)?;
    book.deeds
        .push(deed(asr, days[3], Schedule::EveryDay, "asr"));
    book.count_days(&days);
    let list = badges(&book.records(), day(2026, 10, 9)?, &sources());
    let five = find(&list, "jamaah-five-7")?;
    assert_eq!(five.earned_on, None);
    assert_eq!(five.have, 5);
    Ok(())
}

#[test]
fn congregation_reached_today_earns_today() -> Result<(), Box<dyn std::error::Error>> {
    let first = day(2026, 10, 1)?;
    let mut book = Book::new(first).with_congregation(first);
    let week = days_from(first, 7)?;
    book.count_days(&week);
    let today = week[6];
    let list = badges(&book.records(), today, &sources());
    assert_eq!(find(&list, "jamaah-five-7")?.earned_on, Some(today));
    Ok(())
}
