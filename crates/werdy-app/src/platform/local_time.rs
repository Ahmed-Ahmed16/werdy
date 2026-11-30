use werdy_core::WerdyDay;

/// A fixed offset is minutes east of UTC. Invalid wall times and offsets are errors.
pub fn epoch_millis(date: WerdyDay, minute: u16, offset: i32) -> Result<i64, String> {
    if minute >= 1440 || !(-720..=840).contains(&offset) {
        return Err("invalid reminder time or UTC offset".to_owned());
    }
    date.days_since_unix_epoch()
        .checked_mul(86_400_000)
        .and_then(|midnight| midnight.checked_add(i64::from(minute) * 60_000))
        .and_then(|local| local.checked_sub(i64::from(offset) * 60_000))
        .ok_or_else(|| "reminder epoch is outside range".to_owned())
}

/// Resolves a wall time with the offset at its instant, not the offset at midnight.
/// Chooses one occurrence of a repeated minute. A skipped minute returns None.
pub fn epoch_with_lookup(
    date: WerdyDay,
    minute: u16,
    offset_at: impl Fn(i64) -> i32,
) -> Result<Option<i64>, String> {
    let (_, actual) = epoch_candidates(date, minute, &offset_at)?;
    let resolved = epoch_millis(date, minute, offset_at(actual / 1000))?;
    Ok((resolved == actual).then_some(actual))
}

/// Uses the start of the day when midnight is skipped, expressed with the offset
/// before the gap. Repeated midnights use the same occurrence as clock reminders.
pub fn day_start_with_lookup(
    date: WerdyDay,
    offset_at: impl Fn(i64) -> i32,
) -> Result<i64, String> {
    if let Some(midnight) = epoch_with_lookup(date, 0, &offset_at)? {
        return Ok(midnight);
    }
    let (first, actual) = epoch_candidates(date, 0, &offset_at)?;
    Ok(first.max(actual))
}

fn epoch_candidates(
    date: WerdyDay,
    minute: u16,
    offset_at: &impl Fn(i64) -> i32,
) -> Result<(i64, i64), String> {
    let local = epoch_millis(date, minute, 0)?;
    let first = epoch_millis(date, minute, offset_at(local / 1000))?;
    let actual_offset = offset_at(first / 1000);
    let actual = epoch_millis(date, minute, actual_offset)?;
    Ok((first, actual))
}
