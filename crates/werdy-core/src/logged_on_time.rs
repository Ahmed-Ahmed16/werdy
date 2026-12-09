use crate::{OwnerRecords, WerdyDay};

/// Counts of due marks by when they were entered.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LoggedOnTime {
    /// Marks entered on the marked day.
    pub same_day: usize,
    /// Marks entered one day after the marked day.
    pub next_day: usize,
    /// Marks entered two or more days after the marked day.
    pub two_or_more: usize,
    /// Marks whose entry day is earlier than the marked day.
    pub unknown: usize,
}

impl LoggedOnTime {
    /// Marks with known timing, capped at [`usize::MAX`].
    pub fn known(&self) -> usize {
        self.same_day
            .saturating_add(self.next_day)
            .saturating_add(self.two_or_more)
    }

    /// All counted marks, including unknown timing, capped at [`usize::MAX`].
    pub fn total(&self) -> usize {
        self.known().saturating_add(self.unknown)
    }

    /// Whole percent of marks with known timing entered on the same day,
    /// rounded down. Returns `None` when no marks have known timing.
    pub fn same_day_percent(&self) -> Option<u8> {
        // Use a wider integer so capping the count cannot change the share.
        let same_day = self.same_day as u128;
        let known = same_day + self.next_day as u128 + self.two_or_more as u128;
        u8::try_from((same_day * 100).checked_div(known)?).ok()
    }
}

/// Counts present marks, including explicit [`crate::Mark::Missed`] marks,
/// for deeds due on the given days. Credit from notes does not count as a mark.
pub fn logged_on_time(records: &OwnerRecords<'_>, days: &[WerdyDay]) -> LoggedOnTime {
    let mut counts = LoggedOnTime::default();
    for &day in days {
        for deed in records.deeds {
            let Some(entry) = records.marks.get(&(deed.id, day)) else {
                continue;
            };
            if deed
                .due_rule_on(day, &records.calendar, records.marks)
                .is_none()
            {
                continue;
            }
            let bucket = match entry.entered_on.days_since(day) {
                0 => &mut counts.same_day,
                1 => &mut counts.next_day,
                2.. => &mut counts.two_or_more,
                _ => &mut counts.unknown,
            };
            *bucket = bucket.saturating_add(1);
        }
    }
    counts
}
