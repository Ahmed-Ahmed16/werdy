//! Section counts, chip selection, fold choices and the first open deed of the
//! daily sheet.

use std::collections::BTreeMap;

use werdy_core::{
    DailySheet, DeedId, SheetRow, SheetSlot, SlotKey, TodaySummary, Weekday, WerdyDay,
};

#[derive(Clone, Copy, PartialEq)]
pub struct SlotProgress {
    pub marked: usize,
    pub total: usize,
    pub complete: bool,
}

pub struct SectionView {
    pub slot: SheetSlot,
    pub progress: SlotProgress,
    pub current: bool,
}

/// Chips follow visible sections in sheet order. Counts still describe the day
/// when the owner filters the rows to unmarked deeds.
pub fn section_views(
    shown: DailySheet,
    full: Option<&DailySheet>,
    current: Option<&str>,
) -> Vec<SectionView> {
    shown
        .slots
        .into_iter()
        .filter(|slot| !slot.rows.is_empty())
        .map(|slot| {
            let counted_slot = full
                .and_then(|sheet| sheet.slots.iter().find(|other| other.slot == slot.slot))
                .unwrap_or(&slot);
            let (marked, total) = section_count(&counted_slot.rows);
            SectionView {
                progress: SlotProgress {
                    marked,
                    total,
                    complete: counted_slot.complete,
                },
                current: current == Some(slot.slot.0.as_str()),
                slot,
            }
        })
        .collect()
}

/// Marked deeds and counted deeds in a section. A miss counts as marked
/// because the person has dealt with it. An unmarked when it comes up deed is
/// not counted (decision 0047, see `SheetRow::counts_in_section`).
fn section_count(rows: &[SheetRow]) -> (usize, usize) {
    let marked = rows.iter().filter(|row| row.mark.is_some()).count();
    let counted = rows.iter().filter(|row| row.counts_in_section()).count();
    (marked, counted)
}

/// Manual choices for each viewed date during the current werdy day.
pub struct FoldChoices {
    today: WerdyDay,
    choices: BTreeMap<(WerdyDay, SlotKey), bool>,
}

impl FoldChoices {
    pub fn new(today: WerdyDay) -> Self {
        Self {
            today,
            choices: BTreeMap::new(),
        }
    }

    pub fn is_for(&self, today: WerdyDay) -> bool {
        self.today == today
    }

    pub fn reset_for(&mut self, today: WerdyDay) {
        if !self.is_for(today) {
            *self = Self::new(today);
        }
    }

    /// What the person chose for this section today, if anything.
    pub fn chosen(&self, today: WerdyDay, viewed: WerdyDay, key: &SlotKey) -> Option<bool> {
        if !self.is_for(today) {
            return None;
        }
        self.choices.get(&(viewed, key.clone())).copied()
    }

    pub fn set<'a>(
        &mut self,
        today: WerdyDay,
        viewed: WerdyDay,
        keys: impl IntoIterator<Item = &'a SlotKey>,
        open: bool,
    ) {
        self.reset_for(today);
        for key in keys {
            self.choices.insert((viewed, key.clone()), open);
        }
    }
}

/// How one section is drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Drawn {
    Open,
    /// Finished a moment ago: its rows are still there, on their way shut.
    Closing,
    Closed,
}

/// Keeps the rows of a section for a moment after it is finished, so the list
/// does not jump under the finger (decision 0082). Only a section that was on
/// screen open closes this way; a fold made by hand happens at once.
#[derive(Default)]
pub struct FoldDelay {
    /// The sections of the last draw.
    drawn: BTreeMap<(WerdyDay, SlotKey), Drawn>,
}

impl FoldDelay {
    /// Takes each section on screen as its key, whether it folds on its own
    /// now and what the person chose for it, and says how to draw each one.
    pub fn draw(
        &mut self,
        day: WerdyDay,
        sections: impl IntoIterator<Item = (SlotKey, bool, Option<bool>)>,
    ) -> Vec<Drawn> {
        let before = std::mem::take(&mut self.drawn);
        sections
            .into_iter()
            .map(|(key, finished, chosen)| {
                let key = (day, key);
                let drawn = match chosen {
                    Some(true) => Drawn::Open,
                    Some(false) => Drawn::Closed,
                    None if !finished => Drawn::Open,
                    None => match before.get(&key) {
                        Some(Drawn::Open | Drawn::Closing) => Drawn::Closing,
                        Some(Drawn::Closed) | None => Drawn::Closed,
                    },
                };
                self.drawn.insert(key, drawn);
                drawn
            })
            .collect()
    }

    /// The rows of a closing section have left the screen. A fold that was
    /// cancelled in the meantime is not closing any more and stays as it is.
    pub fn folded(&mut self, day: WerdyDay, key: &SlotKey) {
        if let Some(drawn) = self.drawn.get_mut(&(day, key.clone()))
            && *drawn == Drawn::Closing
        {
            *drawn = Drawn::Closed;
        }
    }
}

/// The highest deed on the screen that still waits for a mark, with its
/// section. An unmarked when it comes up deed is not waiting.
pub fn first_open<'a>(
    slots: impl IntoIterator<Item = &'a SheetSlot>,
) -> Option<(&'a SlotKey, DeedId)> {
    slots.into_iter().find_map(|slot| {
        slot.rows
            .iter()
            .find(|row| row.mark.is_none() && row.counts_in_section())
            .map(|row| (&slot.slot, row.deed_id))
    })
}

/// Puts each fard prayer first in its section: the on time deed, then its
/// congregation deeds, then the other rows in the order they had.
pub fn prayers_first(sheet: &mut DailySheet, on_time: &[DeedId], congregation: &[DeedId]) {
    let rank = |id: &DeedId| {
        if on_time.contains(id) {
            0
        } else if congregation.contains(id) {
            1
        } else {
            2
        }
    };
    for slot in &mut sheet.slots {
        slot.rows.sort_by_key(|row| rank(&row.deed_id));
    }
}

/// The Dhuhr slot. On a Friday it holds the Jumuah prayer deeds (0059).
const DHUHR: &str = werdy_core::Prayer::Dhuhr.key();
/// The Friday group: ghusl, perfume, Al Kahf and the rest (0059).
const JUMUAH: &str = "jumuah";

/// Starter deeds that decide whether a Friday Dhuhr section is the Jumuah
/// section (see `crate::starter::friday_section_deeds`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FridayDeeds {
    /// Jumuah deeds that sit in the Dhuhr slot.
    pub jumuah: Vec<DeedId>,
    /// Dhuhr deeds that the Friday rule hides.
    pub hidden_dhuhr: Vec<DeedId>,
}

/// Says whether the Dhuhr section is the Jumuah section: the day is a Friday
/// and the Dhuhr slot holds a Jumuah deed and none of the Dhuhr deeds that
/// Jumuah replaces. A Friday whose Dhuhr slot still holds the plain Dhuhr
/// deeds (the Friday the upgrade first ran, an old Friday in history) is
/// not. A deed the owner made in the Dhuhr slot does not decide it.
pub fn jumuah_section(sheet: &DailySheet, deeds: &FridayDeeds) -> bool {
    sheet.day.weekday() == Weekday::Friday
        && sheet.slots.iter().any(|slot| {
            slot.slot.0 == DHUHR
                && slot
                    .rows
                    .iter()
                    .any(|row| deeds.jumuah.contains(&row.deed_id))
                && !slot
                    .rows
                    .iter()
                    .any(|row| deeds.hidden_dhuhr.contains(&row.deed_id))
        })
}

/// When the Dhuhr section is the Jumuah section, the screen joins the Friday
/// group into it, kept under the Dhuhr key and named Jumuah by
/// `section_name_key`. The Jumuah prayer deeds stay first, then the Friday
/// group. Only the screen joins them: marks, reports and habits still read
/// each deed in its own place, so a Dhuhr report row never counts ghusl.
pub fn friday_as_one_section(sheet: &mut DailySheet, deeds: &FridayDeeds) {
    if !jumuah_section(sheet, deeds) {
        return;
    }
    // Find both before removing the group, so its deeds never leave the screen.
    let Some(group_at) = sheet.slots.iter().position(|slot| slot.slot.0 == JUMUAH) else {
        return;
    };
    if !sheet.slots.iter().any(|slot| slot.slot.0 == DHUHR) {
        return;
    }
    let group = sheet.slots.remove(group_at);
    let Some(dhuhr) = sheet.slots.iter_mut().find(|slot| slot.slot.0 == DHUHR) else {
        return;
    };
    // `complete` means the section has counted deeds and each earned full
    // credit, so a part with no counted deeds neither helps nor blocks it.
    let counted = |slot: &SheetSlot| slot.rows.iter().any(SheetRow::counts_in_section);
    let (dhuhr_counted, group_counted) = (counted(dhuhr), counted(&group));
    dhuhr.complete = (dhuhr.complete || !dhuhr_counted)
        && (group.complete || !group_counted)
        && (dhuhr_counted || group_counted);
    dhuhr.all_entered &= group.all_entered;
    dhuhr.rows.extend(group.rows);
}

/// The text key for a section's name. The Dhuhr section takes the Jumuah
/// name when it is the Jumuah section (see `jumuah_section`).
pub fn section_name_key(slot: &SlotKey, jumuah: bool) -> String {
    if jumuah && slot.0 == DHUHR {
        crate::starter::place_name_key(JUMUAH)
    } else {
        crate::starter::place_name_key(&slot.0)
    }
}

/// A section folds on its own once every counted deed is marked, unless a
/// deed in it is yellow: a yellow row keeps its note button in view.
pub fn folds_on_its_own(slot: &SheetSlot, yellow: &[DeedId]) -> bool {
    slot.all_entered && !slot.rows.iter().any(|row| yellow.contains(&row.deed_id))
}

/// Whether today has nothing left: every expected deed is done or missed, and
/// there is at least one. A partial mark may be a count still going up, and a
/// line that appears then would move the stepper between two taps.
pub fn day_is_clear(summary: &TodaySummary) -> bool {
    summary.open == 0 && summary.partial == 0 && summary.done + summary.missed > 0
}

/// The fold button opens all sections only when every section is folded.
pub fn fold_all_opens(open: &[bool]) -> bool {
    !open.is_empty() && open.iter().all(|open| !open)
}

#[derive(Debug, PartialEq)]
pub enum SheetJump<'a> {
    OpenReminder(&'a SlotKey),
    Current(&'a SlotKey),
}

pub fn first_sheet_jump<'a>(
    shown: &'a [SlotKey],
    order: &[SlotKey],
    reminder: Option<&SlotKey>,
    clock_slot: Option<&str>,
) -> Option<SheetJump<'a>> {
    if let Some(reminder) = reminder
        && let Some(slot) = shown.iter().find(|slot| *slot == reminder)
    {
        return Some(SheetJump::OpenReminder(slot));
    }
    clock_slot
        .and_then(|slot| nearest_slot(shown, order, slot))
        .map(SheetJump::Current)
}

/// For the first jump of the day, use the wanted slot, the next visible
/// section or the last one. Sections missing from the order sort last.
pub fn nearest_slot<'a>(
    shown: &'a [SlotKey],
    order: &[SlotKey],
    wanted: &str,
) -> Option<&'a SlotKey> {
    let position = |key: &SlotKey| {
        order
            .iter()
            .position(|slot| slot == key)
            .unwrap_or(order.len())
    };
    let wanted_index = order.iter().position(|slot| slot.0 == wanted).unwrap_or(0);
    shown
        .iter()
        .find(|slot| slot.0 == wanted)
        .or_else(|| shown.iter().find(|slot| position(slot) >= wanted_index))
        .or_else(|| shown.last())
}

#[cfg(test)]
mod tests {
    use werdy_core::{Amount, DeedId, Mark, RowTag};

    use super::*;

    fn row(id: u64, mark: Option<Mark>) -> SheetRow {
        SheetRow {
            deed_id: DeedId(id),
            mark,
            added_later: false,
            target: None,
            tag: None,
        }
    }

    /// A choice as the sheet reads it: it wins over folding on its own.
    fn open(
        choices: &FoldChoices,
        today: WerdyDay,
        viewed: WerdyDay,
        key: &SlotKey,
        all_entered: bool,
    ) -> bool {
        choices.chosen(today, viewed, key).unwrap_or(!all_entered)
    }

    #[test]
    fn a_day_is_clear_only_when_marked_deeds_leave_none_open() {
        let day = |done, partial, open, missed| TodaySummary {
            done,
            partial,
            open,
            missed,
        };
        for (summary, clear) in [
            // No deeds are expected, so there is nothing to finish.
            (day(0, 0, 0, 0), false),
            (day(2, 0, 1, 0), false),
            (day(3, 0, 0, 0), true),
            // A missed deed has its mark, so nothing is left.
            (day(2, 0, 0, 1), true),
            // A partial deed may be a count still going up, so not yet.
            (day(0, 1, 0, 2), false),
        ] {
            assert_eq!(day_is_clear(&summary), clear, "{summary:?}");
        }
    }

    #[test]
    fn the_prayer_comes_first_in_its_section_and_the_rest_keep_their_order()
    -> Result<(), werdy_core::Error> {
        let mut sheet = DailySheet {
            day: WerdyDay::new(2026, 11, 30)?,
            slots: vec![SheetSlot {
                slot: SlotKey("fajr".into()),
                rows: vec![row(1, None), row(2, None), row(3, None), row(4, None)],
                complete: false,
                all_entered: false,
            }],
        };
        prayers_first(&mut sheet, &[DeedId(4)], &[DeedId(2)]);
        let order: Vec<_> = sheet.slots[0]
            .rows
            .iter()
            .map(|row| row.deed_id.0)
            .collect();
        assert_eq!(order, [4, 2, 1, 3]);
        Ok(())
    }

    fn section(key: &str, rows: Vec<SheetRow>, complete: bool, all_entered: bool) -> SheetSlot {
        SheetSlot {
            slot: SlotKey(key.into()),
            rows,
            complete,
            all_entered,
        }
    }

    fn friday_sheet(day: WerdyDay) -> DailySheet {
        DailySheet {
            day,
            slots: vec![
                section("fajr", vec![row(1, None)], false, false),
                section(
                    "dhuhr",
                    vec![row(2, Some(Mark::Done)), row(3, None)],
                    false,
                    false,
                ),
                section("jumuah", vec![row(4, None), row(5, None)], false, false),
                section("asr", vec![row(6, None)], false, false),
            ],
        }
    }

    /// Deed 2 is the Jumuah prayer in `friday_sheet`; deed 9 is a hidden
    /// Dhuhr deed that the sheet does not hold.
    fn jumuah_deeds() -> FridayDeeds {
        FridayDeeds {
            jumuah: vec![DeedId(2)],
            hidden_dhuhr: vec![DeedId(9)],
        }
    }

    fn section_keys(sheet: &DailySheet) -> Vec<&str> {
        sheet
            .slots
            .iter()
            .map(|slot| slot.slot.0.as_str())
            .collect()
    }

    #[test]
    fn on_friday_the_friday_group_joins_the_dhuhr_section_after_the_prayer_deeds()
    -> Result<(), werdy_core::Error> {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let mut sheet = friday_sheet(friday);
        assert!(jumuah_section(&sheet, &jumuah_deeds()));
        friday_as_one_section(&mut sheet, &jumuah_deeds());
        assert_eq!(section_keys(&sheet), ["fajr", "dhuhr", "asr"]);
        let order: Vec<_> = sheet.slots[1]
            .rows
            .iter()
            .map(|row| row.deed_id.0)
            .collect();
        assert_eq!(order, [2, 3, 4, 5]);
        Ok(())
    }

    #[test]
    fn on_other_days_the_sections_stay_apart() -> Result<(), werdy_core::Error> {
        let thursday = WerdyDay::new(2026, 12, 10)?;
        let mut sheet = friday_sheet(thursday);
        let before = sheet.clone();
        assert!(!jumuah_section(&sheet, &jumuah_deeds()));
        friday_as_one_section(&mut sheet, &jumuah_deeds());
        assert_eq!(sheet, before);
        Ok(())
    }

    #[test]
    fn friday_group_stays_its_own_section_when_no_dhuhr_deed_is_due()
    -> Result<(), werdy_core::Error> {
        let mut sheet = friday_sheet(WerdyDay::new(2026, 12, 11)?);
        sheet.slots.remove(1);
        let before = sheet.clone();
        assert!(!jumuah_section(&sheet, &jumuah_deeds()));
        friday_as_one_section(&mut sheet, &jumuah_deeds());
        assert_eq!(sheet, before);
        Ok(())
    }

    #[test]
    fn a_friday_dhuhr_section_with_only_plain_dhuhr_deeds_keeps_its_name_and_stays_apart()
    -> Result<(), werdy_core::Error> {
        // The Friday the upgrade first runs, an old Friday, or a Dhuhr deed the
        // owner keeps on Friday: the Dhuhr slot holds no Jumuah deed.
        let mut sheet = friday_sheet(WerdyDay::new(2026, 12, 11)?);
        let before = sheet.clone();
        let no_jumuah_deed = FridayDeeds {
            jumuah: vec![DeedId(9)],
            hidden_dhuhr: Vec::new(),
        };
        assert!(!jumuah_section(&sheet, &no_jumuah_deed));
        friday_as_one_section(&mut sheet, &no_jumuah_deed);
        assert_eq!(sheet, before);
        // A Jumuah deed beside a plain Dhuhr deed is still the Dhuhr section.
        let beside_dhuhr = FridayDeeds {
            jumuah: vec![DeedId(2)],
            hidden_dhuhr: vec![DeedId(3)],
        };
        assert!(!jumuah_section(&sheet, &beside_dhuhr));
        friday_as_one_section(&mut sheet, &beside_dhuhr);
        assert_eq!(sheet, before);
        Ok(())
    }

    #[test]
    fn the_joined_section_is_complete_and_entered_only_when_both_parts_are()
    -> Result<(), werdy_core::Error> {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let done = |id| row(id, Some(Mark::Done));
        let join = |dhuhr: SheetSlot, group: SheetSlot| {
            let mut sheet = DailySheet {
                day: friday,
                slots: vec![dhuhr, group],
            };
            friday_as_one_section(
                &mut sheet,
                &FridayDeeds {
                    jumuah: vec![DeedId(1)],
                    hidden_dhuhr: Vec::new(),
                },
            );
            assert_eq!(sheet.slots.len(), 1, "the two parts were not joined");
            (sheet.slots[0].complete, sheet.slots[0].all_entered)
        };
        assert_eq!(
            join(
                section("dhuhr", vec![done(1)], true, true),
                section("jumuah", vec![done(2)], true, true)
            ),
            (true, true)
        );
        assert_eq!(
            join(
                section("dhuhr", vec![done(1)], true, true),
                section("jumuah", vec![row(2, None)], false, false)
            ),
            (false, false)
        );
        assert_eq!(
            join(
                section("dhuhr", vec![row(1, Some(Mark::Missed))], false, true),
                section("jumuah", vec![done(2)], true, true)
            ),
            (false, true)
        );
        // A part with no counted deed neither blocks nor makes the section complete.
        let mut later = row(2, None);
        later.tag = Some(RowTag::WhenItComesUp);
        assert_eq!(
            join(
                section("dhuhr", vec![done(1)], true, true),
                section("jumuah", vec![later.clone()], false, true)
            ),
            (true, true)
        );
        // Two parts with no counted deed make no complete section.
        let mut jumuah_later = row(1, None);
        jumuah_later.tag = Some(RowTag::WhenItComesUp);
        assert_eq!(
            join(
                section("dhuhr", vec![jumuah_later], false, true),
                section("jumuah", vec![later], false, true)
            ),
            (false, true)
        );
        Ok(())
    }

    #[test]
    fn the_jumuah_section_is_named_jumuah() {
        let dhuhr = SlotKey("dhuhr".into());
        assert_eq!(section_name_key(&dhuhr, true), "group-jumuah");
        assert_eq!(section_name_key(&dhuhr, false), "slot-dhuhr");
        assert_eq!(section_name_key(&SlotKey("asr".into()), true), "slot-asr");
        assert_eq!(
            section_name_key(&SlotKey("jumuah".into()), false),
            "group-jumuah"
        );
    }

    #[test]
    fn a_marked_section_stays_open_while_a_deed_in_it_is_yellow() {
        let slot = SheetSlot {
            slot: SlotKey("morning".into()),
            rows: vec![
                row(1, Some(Mark::Done)),
                row(2, Some(Mark::partial_without_target())),
            ],
            complete: false,
            all_entered: true,
        };
        assert!(!folds_on_its_own(&slot, &[DeedId(2)]));
        assert!(folds_on_its_own(&slot, &[DeedId(9)]));
        let open = SheetSlot {
            all_entered: false,
            ..slot
        };
        assert!(!folds_on_its_own(&open, &[]));
    }

    #[test]
    fn the_chip_strip_keeps_day_counts_in_the_unmarked_view() -> Result<(), werdy_core::Error> {
        let day = WerdyDay::new(2026, 11, 26)?;
        let full = DailySheet {
            day,
            slots: vec![
                SheetSlot {
                    slot: SlotKey("asr".into()),
                    rows: vec![row(1, Some(Mark::Missed)), row(2, None)],
                    complete: false,
                    all_entered: false,
                },
                SheetSlot {
                    slot: SlotKey("quran".into()),
                    rows: vec![row(3, Some(Mark::Done))],
                    complete: true,
                    all_entered: true,
                },
            ],
        };
        let shown = full.clone().unmarked_only();
        let sections = section_views(shown, Some(&full), Some("asr"));
        let chips: Vec<_> = sections
            .iter()
            .map(|section| {
                (
                    section.slot.slot.0.as_str(),
                    section.progress.marked,
                    section.progress.total,
                    section.current,
                )
            })
            .collect();
        assert_eq!(chips, [("asr", 1, 2, true)]);
        assert_eq!(
            section_views(full, None, Some("isha"))
                .iter()
                .filter(|section| section.current)
                .count(),
            0
        );
        Ok(())
    }

    #[test]
    fn a_new_werdy_day_discards_fold_choices_even_when_viewing_the_same_past_day()
    -> Result<(), werdy_core::Error> {
        let today = WerdyDay::new(2026, 11, 26)?;
        let tomorrow = WerdyDay::new(2026, 11, 27)?;
        let past = WerdyDay::new(2026, 11, 25)?;
        let fajr = SlotKey("fajr".into());
        let asr = SlotKey("asr".into());
        let mut choices = FoldChoices::new(today);

        choices.set(today, past, [&fajr], false);
        choices.set(today, past, [&asr], true);
        assert!(!open(&choices, today, past, &fajr, false));
        assert!(open(&choices, today, past, &asr, true));
        assert!(open(&choices, today, today, &fajr, false));

        choices.reset_for(tomorrow);
        assert!(open(&choices, tomorrow, past, &fajr, false));
        assert!(!open(&choices, tomorrow, past, &asr, true));
        choices.reset_for(today);
        assert!(open(&choices, today, past, &fajr, false));
        Ok(())
    }

    #[test]
    fn every_mark_counts_including_misses_and_zero_counts() {
        let rows = [
            row(1, None),
            row(2, Some(Mark::Done)),
            row(3, Some(Mark::Missed)),
            row(4, Some(Mark::Count(Amount::whole(0)))),
            row(5, Some(Mark::partial_without_target())),
            row(6, Some(Mark::Count(Amount::whole(120)))),
        ];
        assert_eq!(section_count(&rows), (5, 6));
    }

    #[test]
    fn an_unmarked_when_it_comes_up_deed_is_left_out_of_the_section_count() {
        let comes_up = |id, mark| SheetRow {
            tag: Some(RowTag::WhenItComesUp),
            ..row(id, mark)
        };
        let rows = [
            row(1, Some(Mark::Done)),
            row(2, None),
            comes_up(3, None),
            comes_up(4, Some(Mark::Missed)),
        ];
        assert_eq!(section_count(&rows), (2, 3));
    }

    #[test]
    fn the_fold_all_button_opens_only_when_every_slot_is_folded() {
        assert!(!fold_all_opens(&[true, false, true]));
        assert!(!fold_all_opens(&[true]));
        assert!(fold_all_opens(&[false, false]));
        // With no slots there is nothing to open.
        assert!(!fold_all_opens(&[]));
    }

    fn keys(names: &[&str]) -> Vec<SlotKey> {
        names
            .iter()
            .map(|name| SlotKey((*name).to_owned()))
            .collect()
    }

    #[test]
    fn a_visible_reminder_opens_even_when_notices_block_the_clock_jump() {
        let order = keys(&["fajr", "dhuhr", "asr"]);
        let shown = keys(&["fajr", "asr"]);
        assert_eq!(
            first_sheet_jump(&shown, &order, Some(&order[2]), None),
            Some(SheetJump::OpenReminder(&shown[1]))
        );
        assert_eq!(
            first_sheet_jump(&shown, &order, Some(&order[2]), Some("fajr")),
            Some(SheetJump::OpenReminder(&shown[1]))
        );
    }

    #[test]
    fn a_hidden_reminder_leaves_the_ordinary_clock_jump_in_charge() {
        let order = keys(&["fajr", "dhuhr", "asr"]);
        let shown = keys(&["fajr", "asr"]);
        assert_eq!(
            first_sheet_jump(&shown, &order, Some(&order[1]), None),
            None
        );
        assert_eq!(
            first_sheet_jump(&shown, &order, Some(&order[1]), Some("fajr")),
            Some(SheetJump::Current(&shown[0]))
        );
    }

    #[test]
    fn the_initial_jump_uses_the_wanted_section_or_the_next_one_with_deeds() {
        let order = keys(&[
            "fajr", "morning", "dhuhr", "asr", "maghrib", "isha", "night",
        ]);
        let shown = keys(&["fajr", "dhuhr", "isha"]);
        assert_eq!(nearest_slot(&shown, &order, "dhuhr"), Some(&shown[1]));
        assert_eq!(nearest_slot(&shown, &order, "asr"), Some(&shown[2]));
        assert_eq!(nearest_slot(&shown, &order, "morning"), Some(&shown[1]));
        // Past the last slot with deeds, the last one stays current.
        assert_eq!(nearest_slot(&shown, &order, "night"), Some(&shown[2]));
        assert_eq!(nearest_slot(&[], &order, "night"), None);
    }

    #[test]
    fn the_first_open_deed_is_the_highest_one_still_waiting_for_a_mark() {
        let mut later = row(3, None);
        later.tag = Some(RowTag::WhenItComesUp);
        let slots = [
            section("fajr", vec![row(1, Some(Mark::Done))], true, true),
            // An unmarked when it comes up deed is not waiting for a mark.
            section(
                "dhuhr",
                vec![row(2, Some(Mark::Missed)), later],
                false,
                true,
            ),
            section(
                "asr",
                vec![row(4, Some(Mark::Done)), row(5, None)],
                false,
                false,
            ),
            section("isha", vec![row(6, None)], false, false),
        ];
        assert_eq!(
            first_open(&slots),
            Some((&SlotKey("asr".into()), DeedId(5)))
        );
        assert_eq!(first_open(&slots[..2]), None);
        assert_eq!(first_open(&[]), None);
    }

    fn fold_day(day: u8) -> Result<WerdyDay, werdy_core::Error> {
        WerdyDay::new(2026, 12, day)
    }

    /// One section, fajr: whether it is finished and what the person chose.
    fn draw_one(
        delay: &mut FoldDelay,
        day: WerdyDay,
        finished: bool,
        chosen: Option<bool>,
    ) -> Vec<Drawn> {
        delay.draw(day, [(SlotKey("fajr".into()), finished, chosen)])
    }

    #[test]
    fn a_section_finished_on_screen_closes_gently_and_then_stays_closed()
    -> Result<(), werdy_core::Error> {
        let (day, fajr) = (fold_day(9)?, SlotKey("fajr".into()));
        let mut delay = FoldDelay::default();
        assert_eq!(draw_one(&mut delay, day, false, None), [Drawn::Open]);
        assert_eq!(draw_one(&mut delay, day, true, None), [Drawn::Closing]);
        // Another redraw before the fold ends does not cut it short.
        assert_eq!(draw_one(&mut delay, day, true, None), [Drawn::Closing]);
        delay.folded(day, &fajr);
        assert_eq!(draw_one(&mut delay, day, true, None), [Drawn::Closed]);
        Ok(())
    }

    #[test]
    fn a_mark_taken_back_before_the_fold_ends_leaves_the_section_open()
    -> Result<(), werdy_core::Error> {
        let (day, fajr) = (fold_day(9)?, SlotKey("fajr".into()));
        let mut delay = FoldDelay::default();
        draw_one(&mut delay, day, false, None);
        draw_one(&mut delay, day, true, None);
        assert_eq!(draw_one(&mut delay, day, false, None), [Drawn::Open]);
        // The fold that was cancelled may still report that it ended.
        delay.folded(day, &fajr);
        assert_eq!(draw_one(&mut delay, day, false, None), [Drawn::Open]);
        Ok(())
    }

    #[test]
    fn nothing_folds_gently_unless_it_was_on_screen_open() -> Result<(), werdy_core::Error> {
        // A section finished before the sheet was drawn starts closed.
        let mut delay = FoldDelay::default();
        assert_eq!(
            draw_one(&mut delay, fold_day(9)?, true, None),
            [Drawn::Closed]
        );
        // Another day's section of the same name is not the one that was open.
        let mut delay = FoldDelay::default();
        draw_one(&mut delay, fold_day(9)?, false, None);
        assert_eq!(
            draw_one(&mut delay, fold_day(8)?, true, None),
            [Drawn::Closed]
        );
        // A section that left the screen and came back finished is closed too.
        let mut delay = FoldDelay::default();
        draw_one(&mut delay, fold_day(9)?, false, None);
        delay.draw(fold_day(9)?, []);
        assert_eq!(
            draw_one(&mut delay, fold_day(9)?, true, None),
            [Drawn::Closed]
        );
        Ok(())
    }

    #[test]
    fn a_fold_made_by_hand_happens_at_once() -> Result<(), werdy_core::Error> {
        let day = fold_day(9)?;
        let mut delay = FoldDelay::default();
        assert_eq!(draw_one(&mut delay, day, false, None), [Drawn::Open]);
        assert_eq!(
            draw_one(&mut delay, day, false, Some(false)),
            [Drawn::Closed]
        );
        // Opened by hand, a finished section stays open.
        assert_eq!(draw_one(&mut delay, day, true, Some(true)), [Drawn::Open]);
        // Closed by hand while closing, it closes at once.
        draw_one(&mut delay, day, false, None);
        draw_one(&mut delay, day, true, None);
        assert_eq!(
            draw_one(&mut delay, day, true, Some(false)),
            [Drawn::Closed]
        );
        Ok(())
    }
}
