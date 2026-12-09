use crate::score::score_from_totals;
use crate::{DeedId, Error, Fraction, Report, Score, ScoreValue, SlotKey, WerdyDay};

/// The deeds that belong to one habit, grouped by prayer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HabitSource {
    /// Stable habit key.
    pub key: String,
    /// Prayers to score in display order.
    pub prayers: Vec<HabitPrayer>,
}

/// The deeds that count toward a habit for one prayer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HabitPrayer {
    /// Prayer named by its slot key.
    pub prayer: SlotKey,
    /// Every matching deed for this prayer.
    pub deeds: Vec<DeedId>,
}

/// A habit's overall score and its scores by prayer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HabitScore {
    /// Score across all due deeds in the habit.
    pub score: Score,
    /// Scores for prayers with due deeds, in the caller's order.
    pub per_prayer: Vec<(SlotKey, Score)>,
}

/// Pools due deed values from the report over the supplied days.
///
/// Keeps habit and prayer order, skips unknown deeds, and omits habits and
/// prayers with no due deeds. Returns `ScoreOverflow` if a total cannot fit.
pub fn habit_scores(
    report: &Report,
    habits: &[HabitSource],
    days: &[WerdyDay],
) -> Result<Vec<(String, HabitScore)>, Error> {
    let mut scores = Vec::new();
    for habit in habits {
        let mut habit_totals = Totals::default();
        let mut per_prayer = Vec::new();
        for source in &habit.prayers {
            let mut prayer_totals = Totals::default();
            let entries = source
                .deeds
                .iter()
                .filter_map(|id| report.per_deed_days.get(id))
                .flatten()
                .filter(|entry| days.contains(&entry.day));
            for entry in entries {
                prayer_totals.add(entry.value)?;
                habit_totals.add(entry.value)?;
            }
            if prayer_totals.due > 0 {
                per_prayer.push((
                    source.prayer.clone(),
                    score_from_totals(prayer_totals.earned, prayer_totals.due),
                ));
            }
        }
        if habit_totals.due > 0 {
            scores.push((
                habit.key.clone(),
                HabitScore {
                    score: score_from_totals(habit_totals.earned, habit_totals.due),
                    per_prayer,
                },
            ));
        }
    }
    Ok(scores)
}

#[derive(Default)]
struct Totals {
    earned: ScoreValue,
    due: usize,
}

impl Totals {
    fn add(&mut self, deed_value: Fraction) -> Result<(), Error> {
        let due = self.due.checked_add(1).ok_or(Error::ScoreOverflow)?;
        self.earned.add_fraction(deed_value)?;
        self.due = due;
        Ok(())
    }
}
