use crate::{Error, HijriDate, HijriOffset};

/// Calendar label for a werdy day, stored as days since 1970-01-01.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct WerdyDay(i32);

/// How many days before the sign up day a person may still mark (#170).
/// The owner widened it from 7 to about three months on 2026-12-15.
pub const LATE_SIGN_UP_DAYS: u8 = 90;

/// First day a person who signs up on `sign_up` may mark: the
/// [`LATE_SIGN_UP_DAYS`] days before it. Setup deeds start on this day, but a
/// day in that window counts only once it has a mark
/// ([`crate::Deed::leave_out_unfilled_days`]). Stops at the earliest supported
/// day instead of failing.
pub fn first_markable_day(sign_up: WerdyDay) -> WerdyDay {
    let mut day = sign_up;
    for _ in 0..LATE_SIGN_UP_DAYS {
        match day.previous() {
            Ok(previous) => day = previous,
            Err(_) => break,
        }
    }
    day
}

impl WerdyDay {
    /// Creates a day from a checked Gregorian year, month, and day.
    pub fn new(year: i32, month: u8, day: u8) -> Result<Self, Error> {
        let days_in_month = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap_year(year) => 29,
            2 => 28,
            _ => return Err(Error::InvalidDate),
        };
        if day == 0 || day > days_in_month {
            return Err(Error::InvalidDate);
        }

        // Days from civil date, after Howard Hinnant's public domain algorithm:
        // years start in March, so the leap day falls at the end of the year.
        let year = i64::from(year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_in_era = year - era * 400;
        let month_from_march = i64::from(month) + if month > 2 { -3 } else { 9 };
        let day_in_year = (153 * month_from_march + 2) / 5 + i64::from(day) - 1;
        let day_in_era = year_in_era * 365 + year_in_era / 4 - year_in_era / 100 + day_in_year;
        let days = era * 146_097 + day_in_era - 719_468;
        i32::try_from(days)
            .map(Self)
            .map_err(|_| Error::InvalidDate)
    }

    /// Returns weekday in Monday through Sunday order.
    pub fn weekday(self) -> Weekday {
        match (i64::from(self.0) + 3).rem_euclid(7) {
            0 => Weekday::Monday,
            1 => Weekday::Tuesday,
            2 => Weekday::Wednesday,
            3 => Weekday::Thursday,
            4 => Weekday::Friday,
            5 => Weekday::Saturday,
            _ => Weekday::Sunday,
        }
    }

    /// Returns the next day, or an error at the day count limit.
    pub fn next(self) -> Result<Self, Error> {
        self.0.checked_add(1).map(Self).ok_or(Error::InvalidDate)
    }

    /// Returns the day before, or an error at the day count limit.
    pub fn previous(self) -> Result<Self, Error> {
        self.0.checked_sub(1).map(Self).ok_or(Error::InvalidDate)
    }

    /// Creates a day from a count of days since 1970-01-01.
    /// Errors when the count is outside the supported day range.
    pub fn from_unix_days(days: i64) -> Result<Self, Error> {
        i32::try_from(days)
            .map(Self)
            .map_err(|_| Error::InvalidDate)
    }

    /// Returns Gregorian year and month of this werdy day label.
    pub fn year_month(self) -> (i32, u8) {
        let (year, month, _) = self.date_parts();
        (year, month)
    }

    /// Returns Gregorian year, month, and day of this werdy day label.
    pub fn date_parts(self) -> (i32, u8, u8) {
        // Civil date from days, after Howard Hinnant's public domain algorithm.
        let days = i64::from(self.0) + 719_468;
        let era = days.div_euclid(146_097);
        let day_in_era = days - era * 146_097;
        let year_in_era =
            (day_in_era - day_in_era / 1_460 + day_in_era / 36_524 - day_in_era / 146_096) / 365;
        let year = year_in_era + era * 400;
        let day_in_year = day_in_era - (365 * year_in_era + year_in_era / 4 - year_in_era / 100);
        let month_from_march = (5 * day_in_year + 2) / 153;
        let day = day_in_year - (153 * month_from_march + 2) / 5 + 1;
        let month = month_from_march + if month_from_march < 10 { 3 } else { -9 };
        let year = year + i64::from(month <= 2);
        (year as i32, month as u8, day as u8)
    }

    /// Returns the tabular Hijri date of this day, moved by the owner's offset.
    /// Errors only at the day count limit.
    pub fn hijri(self, offset: HijriOffset) -> Result<HijriDate, Error> {
        HijriDate::from_day(self, offset)
    }

    /// Returns the civil day count since 1970-01-01.
    pub fn days_since_unix_epoch(self) -> i64 {
        i64::from(self.0)
    }

    pub(crate) fn checked_sub_days(self, days: i64) -> Option<Self> {
        let count = i64::from(self.0).checked_sub(days)?;
        i32::try_from(count).ok().map(Self)
    }

    pub(crate) fn checked_add_days(self, days: i64) -> Option<Self> {
        let count = i64::from(self.0).checked_add(days)?;
        i32::try_from(count).ok().map(Self)
    }

    /// Days since the Saturday that starts this day's week, from 0 to 6.
    /// The werdy week runs Saturday to Friday (decision 0047).
    pub(crate) fn days_since_saturday(self) -> i64 {
        // Day 0 (1970-01-01) was a Thursday, five days after a Saturday.
        (i64::from(self.0) + 5).rem_euclid(7)
    }

    pub(crate) fn days_since(self, earlier: Self) -> i64 {
        i64::from(self.0) - i64::from(earlier.0)
    }
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Weekday in Monday through Sunday order.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Weekday {
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
    /// Sunday.
    Sunday,
}
