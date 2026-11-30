use crate::{Error, WerdyDay};

/// One day label with its start and end in UTC milliseconds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct DayBoundary {
    pub day: WerdyDay,
    pub start_ms: i64,
    pub end_ms: i64,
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
