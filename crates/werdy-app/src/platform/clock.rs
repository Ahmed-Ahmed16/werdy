//! Which werdy day it is and when Fajr starts: the day logic of the
//! platform layer, moved out of `platform.rs` (#450).

use werdy_calendar::{Date, LocalTime, Method, Place, fajr};
use werdy_core::{Error, WerdyDay};
use werdy_store::Settings;

use super::*;

/// Returns local calendar date when no location is saved.
pub fn today() -> Result<WerdyDay, Error> {
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        let year = i32::try_from(now.get_full_year()).map_err(|_| Error::InvalidDate)?;
        let month = u8::try_from(now.get_month() + 1).map_err(|_| Error::InvalidDate)?;
        let day = u8::try_from(now.get_date()).map_err(|_| Error::InvalidDate)?;
        WerdyDay::new(year, month, day)
    }
    #[cfg(target_os = "android")]
    {
        android::clock().map(|clock| clock.day)
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        const SECONDS_PER_DAY: u64 = 86_400;
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::InvalidDate)?
            .as_secs();
        let days = i64::try_from(seconds / SECONDS_PER_DAY).map_err(|_| Error::InvalidDate)?;
        WerdyDay::from_unix_days(days)
    }
}

pub(super) fn calendar_parts(
    day: WerdyDay,
    offset: i32,
    settings: &Settings,
) -> Result<Option<(Date, Place)>, Error> {
    let Some(location) = &settings.location else {
        return Ok(None);
    };
    let (year, month, date) = day.date_parts();
    let year = u16::try_from(year).map_err(|_| Error::InvalidDate)?;
    let calendar_date = Date::new(year, month, date).map_err(|_| Error::InvalidDate)?;
    let (latitude, longitude) = location.coordinates();
    let place = Place::new(latitude, longitude, offset).map_err(|_| Error::InvalidDate)?;
    Ok(Some((calendar_date, place)))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn browser_midnight() -> js_sys::Date {
    let now = js_sys::Date::new_0();
    js_sys::Date::new_with_year_month_day(
        now.get_full_year(),
        now.get_month() as i32,
        now.get_date() as i32,
    )
}

#[cfg(target_arch = "wasm32")]
pub(super) fn browser_offset_at_fajr(midnight: &js_sys::Date, minutes: u16) -> i32 {
    let instant = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(
        midnight.get_time() + f64::from(minutes) * 60_000.0,
    ));
    -(instant.get_timezone_offset() as i32)
}

pub(super) fn fajr_with_offset_lookup(
    day: WerdyDay,
    settings: &Settings,
    midnight_offset: i32,
    offset_at_fajr: impl Fn(u16) -> i32,
) -> Result<Option<u16>, Error> {
    let Some((date, place)) = calendar_parts(day, midnight_offset, settings)? else {
        return Ok(None);
    };
    let first = match fajr(date, place, Method::from(settings.prayer_method)) {
        Ok(time) => time.minutes_since_midnight(),
        Err(werdy_calendar::Error::FajrDoesNotOccur) => return Ok(None),
        Err(_) => return Err(Error::InvalidDate),
    };
    let actual_offset = offset_at_fajr(first);
    if actual_offset == midnight_offset {
        return Ok(Some(first));
    }
    let place = Place::new(place.latitude(), place.longitude(), actual_offset)
        .map_err(|_| Error::InvalidDate)?;
    fajr(date, place, Method::from(settings.prayer_method))
        .map(|time| Some(time.minutes_since_midnight()))
        .map_err(|_| Error::InvalidDate)
}

pub(super) fn day_for_with_offset_lookup(
    day: WerdyDay,
    hour: u8,
    minute: u8,
    midnight_offset: i32,
    settings: &Settings,
    offset_at_fajr: impl Fn(u16) -> i32,
) -> Result<WerdyDay, Error> {
    LocalTime::new(hour, minute).map_err(|_| Error::InvalidDate)?;
    let Some(fajr_minutes) =
        fajr_with_offset_lookup(day, settings, midnight_offset, offset_at_fajr)?
    else {
        return Ok(day);
    };
    if u16::from(hour) * 60 + u16::from(minute) < fajr_minutes {
        day.previous()
    } else {
        Ok(day)
    }
}

/// Pure date boundary. Browser supplies local time and offset for this date.
#[cfg(any(test, not(any(target_arch = "wasm32", target_os = "android"))))]
pub fn day_for(
    day: WerdyDay,
    hour: u8,
    minute: u8,
    offset: i32,
    settings: &Settings,
) -> Result<WerdyDay, Error> {
    day_for_with_offset_lookup(day, hour, minute, offset, settings, |_| offset)
}

/// Browser local offset is read for the calendar date, including daylight saving.
pub fn today_with_settings(settings: &Settings) -> Result<WerdyDay, Error> {
    #[cfg(not(target_os = "android"))]
    let day = today()?;
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        let date = browser_midnight();
        let offset = -(date.get_timezone_offset() as i32);
        day_for_with_offset_lookup(
            day,
            now.get_hours() as u8,
            now.get_minutes() as u8,
            offset,
            settings,
            |minutes| browser_offset_at_fajr(&date, minutes),
        )
    }
    #[cfg(target_os = "android")]
    {
        let clock = android::clock()?;
        day_for_with_offset_lookup(
            clock.day,
            clock.hour,
            clock.minute,
            clock.midnight_offset(),
            settings,
            |minutes| clock.offset_at_fajr(minutes),
        )
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        day_for(day, 12, 0, 0, settings)
    }
}

/// Today's Fajr in local clock minutes, for the selected place.
pub fn fajr_today(settings: &Settings) -> Result<Option<u16>, Error> {
    #[cfg(not(target_os = "android"))]
    let day = today()?;
    #[cfg(target_arch = "wasm32")]
    {
        let date = browser_midnight();
        let offset = -(date.get_timezone_offset() as i32);
        fajr_with_offset_lookup(day, settings, offset, |minutes| {
            browser_offset_at_fajr(&date, minutes)
        })
    }
    #[cfg(target_os = "android")]
    {
        let clock = android::clock()?;
        fajr_with_offset_lookup(clock.day, settings, clock.midnight_offset(), |minutes| {
            clock.offset_at_fajr(minutes)
        })
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let offset = 0;
        fajr_with_offset_lookup(day, settings, offset, |_| offset)
    }
}

pub fn day_boundaries(
    settings: &Settings,
    length: u16,
) -> Result<Vec<werdy_core::DayBoundary>, Error> {
    #[cfg(target_arch = "wasm32")]
    let offset_at = web_reminders::offset_at;
    #[cfg(target_os = "android")]
    let offset_at = android::offset_at;
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let offset_at = |_| 0;

    let first = today_with_settings(settings)?;
    werdy_core::day_boundaries(first, length, |day| {
        boundary_start(day, settings, offset_at)
    })
}

pub(super) fn boundary_start(
    day: WerdyDay,
    settings: &Settings,
    offset_at: impl Fn(i64) -> i32,
) -> Result<i64, Error> {
    let midnight =
        local_time::day_start_with_lookup(day, &offset_at).map_err(|_| Error::InvalidDate)?;
    let midnight_seconds = midnight / 1000;
    let fajr = fajr_with_offset_lookup(day, settings, offset_at(midnight_seconds), |minutes| {
        offset_at(midnight_seconds + i64::from(minutes) * 60)
    })?;
    match fajr {
        Some(minute) => local_time::epoch_with_lookup(day, minute, offset_at)
            .map_err(|_| Error::InvalidDate)?
            .ok_or(Error::InvalidDate),
        None => Ok(midnight),
    }
}

/// Local hour and minute for the temporary time slot boundaries.
pub(super) fn local_time() -> (u8, u8) {
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        (now.get_hours() as u8, now.get_minutes() as u8)
    }
    #[cfg(target_os = "android")]
    {
        android::clock().map_or((0, 0), |clock| (clock.hour, clock.minute))
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        (0, 0)
    }
}

/// The current time slot, using the app's temporary clock boundaries.
pub fn local_slot() -> &'static str {
    let (hour, minute) = local_time();
    crate::state::current_slot(hour, minute)
}

#[cfg(any(test, target_os = "android"))]
/// The local day, hour and minute at `seconds` with an offset in minutes.
pub(super) fn local_clock_at(seconds: i64, offset: i32) -> Result<(WerdyDay, u8, u8), Error> {
    let local_seconds = seconds
        .checked_add(i64::from(offset) * 60)
        .ok_or(Error::InvalidDate)?;
    let day = WerdyDay::from_unix_days(local_seconds.div_euclid(86_400))?;
    let minutes = local_seconds.rem_euclid(86_400) / 60;
    Ok((day, (minutes / 60) as u8, (minutes % 60) as u8))
}
