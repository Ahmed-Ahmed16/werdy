use crate::mark::gcd;
use crate::{
    CalendarSettings, Deed, DeedRule, Error, Fraction, Mark, MarkEntry, Marks, ScoreValue, WerdyDay,
};

/// Next day work and the scoring factor saved when it was recorded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CatchUp {
    /// Fraction of the deed caught up.
    pub part: Fraction,
    /// Factor in force when the catch up was made.
    pub factor: Fraction,
    /// Werdy day when the catch up was made.
    pub made_on: WerdyDay,
}

impl CatchUp {
    pub(crate) fn lift(&self, base: Fraction) -> Result<Fraction, Error> {
        let left = gcd(self.part.numerator(), self.factor.denominator());
        let right = gcd(self.factor.numerator(), self.part.denominator());
        let numerator = (self.part.numerator() / left)
            .checked_mul(self.factor.numerator() / right)
            .ok_or(Error::ScoreOverflow)?;
        let denominator = (self.part.denominator() / right)
            .checked_mul(self.factor.denominator() / left)
            .ok_or(Error::ScoreOverflow)?;
        let extra = Fraction::from_ratio(numerator, denominator)?;
        if extra >= base.complement() {
            return Ok(Fraction::ONE);
        }
        let mut total = ScoreValue::from_ratio(base.numerator(), base.denominator())?;
        total.add_fraction(extra)?;
        Fraction::from_ratio(total.numerator(), total.denominator())
    }
}

/// Says whether yesterday's deed can be caught up today.
pub fn can_catch_up(
    deed: &Deed,
    marks: &Marks,
    marked_day: WerdyDay,
    today: WerdyDay,
    calendar: &CalendarSettings,
) -> bool {
    catch_up_base(deed, marks, marked_day, today, calendar)
        .is_ok_and(|(entry, rule)| entry.value(rule) < Fraction::ONE)
}

/// Builds the next day entry with the same base mark and a replacement catch up.
pub fn catch_up(
    deed: &Deed,
    marks: &Marks,
    marked_day: WerdyDay,
    today: WerdyDay,
    calendar: &CalendarSettings,
    part: Fraction,
    factor: Fraction,
) -> Result<MarkEntry, Error> {
    let (entry, rule) = catch_up_base(deed, marks, marked_day, today, calendar)?;
    if part == Fraction::ZERO {
        return Err(Error::CatchUpEmpty);
    }
    let catch_up = CatchUp {
        part,
        factor,
        made_on: today,
    };
    catch_up.lift(entry.mark.exact_value(rule))?;
    Ok(MarkEntry {
        mark: entry.mark,
        entered_on: today,
        catch_up: Some(catch_up),
    })
}

fn catch_up_base<'a>(
    deed: &'a Deed,
    marks: &Marks,
    marked_day: WerdyDay,
    today: WerdyDay,
    calendar: &CalendarSettings,
) -> Result<(MarkEntry, &'a DeedRule), Error> {
    if today.days_since(marked_day) != 1 {
        return Err(Error::CatchUpNotYesterday);
    }
    let marked_rule = deed
        .due_rule_on(marked_day, calendar, marks)
        .ok_or(Error::CatchUpNotDue)?;
    if !deed.rule_on(today).is_some_and(|rule| rule.catch_up) {
        return Err(Error::CatchUpDisabled);
    }
    let entry = marks
        .get(&(deed.id, marked_day))
        .copied()
        .unwrap_or_else(|| MarkEntry::new(Mark::Missed, marked_day));
    if entry.mark.exact_value(marked_rule) == Fraction::ONE {
        return Err(Error::CatchUpAlreadyDone);
    }
    Ok((entry, marked_rule))
}
