use crate::{DAY_MILLIS, Error, WerdyDay, estimated_finished_days};

/// One day label with its start and end in UTC milliseconds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct DayBoundary {
    pub day: WerdyDay,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// The most recent upload and the first day the server observed for this owner.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct DayBoundaryPlan {
    pub first_day: WerdyDay,
    pub boundaries: Vec<DayBoundary>,
}

impl DayBoundaryPlan {
    /// Finds the last day that reached its end. Later days use 24 hour UTC steps.
    pub fn latest_finished(&self, now: i64) -> Result<Option<WerdyDay>, Error> {
        let first = self.boundaries.first().ok_or(Error::InvalidDate)?;
        let last = self.boundaries.last().ok_or(Error::InvalidDate)?;
        if now >= last.end_ms {
            let estimated = estimated_finished_days(last.end_ms, now);
            let offset = i64::try_from(estimated).map_err(|_| Error::InvalidDate)?;
            return last
                .day
                .checked_add_days(offset)
                .ok_or(Error::InvalidDate)
                .map(Some);
        }
        if let Some(row) = self.boundaries.iter().rev().find(|row| now >= row.end_ms) {
            return Ok(Some(row.day));
        }
        // The current upload begins today, so earlier observed labels are finished.
        if now >= first.start_ms && first.day > self.first_day {
            return first.day.previous().map(Some);
        }
        Ok(None)
    }

    /// Like [`Self::latest_finished`], and also answers for a time before the
    /// uploaded window. A day found in `kept`, the rows of an earlier upload,
    /// ends where that upload said. Any other earlier day is taken as 24
    /// hours long. Days before `first_day` are never finished.
    pub fn finished_by(&self, at: i64, kept: &[DayBoundary]) -> Result<Option<WerdyDay>, Error> {
        let first = self.boundaries.first().ok_or(Error::InvalidDate)?;
        if at >= first.start_ms {
            return self.latest_finished(at);
        }
        let window_day = first.day.days_since_unix_epoch();
        // Day `first.day - 1` ends at `first.start_ms`, and so on back.
        let end_of = |day: i64| {
            kept.iter()
                .find(|row| row.day.days_since_unix_epoch() == day)
                .map_or_else(
                    || {
                        let days_back = window_day.saturating_sub(day).saturating_sub(1);
                        first
                            .start_ms
                            .saturating_sub(days_back.saturating_mul(DAY_MILLIS))
                    },
                    |row| row.end_ms,
                )
        };
        let before = first.start_ms.saturating_sub(at);
        let whole_days = before.saturating_add(DAY_MILLIS - 1) / DAY_MILLIS;
        let estimate = window_day.saturating_sub(whole_days.saturating_add(1));
        // A kept day ends within hours of its 24 hour estimate, so the
        // answer lies just above the estimate or a few kept days below it.
        let mut day = estimate.saturating_add(2).min(window_day.saturating_sub(1));
        for _ in 0..kept.len().saturating_add(3) {
            if day < self.first_day.days_since_unix_epoch() {
                return Ok(None);
            }
            if end_of(day) <= at {
                return WerdyDay::from_unix_days(day).map(Some);
            }
            day = day.saturating_sub(1);
        }
        Ok(None)
    }
}

/// Builds consecutive days beginning with the current day. Each end is
/// the next day's start, after accounting for any change to the clock.
pub fn day_boundaries(
    first: WerdyDay,
    length: u16,
    mut start_at: impl FnMut(WerdyDay) -> Result<i64, Error>,
) -> Result<Vec<DayBoundary>, Error> {
    if length == 0 {
        return Ok(Vec::new());
    }
    let mut rows = Vec::with_capacity(usize::from(length));
    let (mut day, mut start_ms) = (first, start_at(first)?);
    for _ in 0..length {
        let next = day.next()?;
        let end_ms = start_at(next)?;
        if end_ms <= start_ms {
            return Err(Error::InvalidDate);
        }
        rows.push(DayBoundary {
            day,
            start_ms,
            end_ms,
        });
        (day, start_ms) = (next, end_ms);
    }
    Ok(rows)
}
