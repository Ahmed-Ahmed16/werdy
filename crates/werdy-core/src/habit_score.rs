use crate::score::ScoreTotals;
use crate::{DeedId, Error, Report, Score, SlotKey, WerdyDay};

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

/// Pools weighted due deed values from the report over the supplied days.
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
        let mut habit_totals = ScoreTotals::default();
        let mut per_prayer = Vec::new();
        for source in &habit.prayers {
            let mut prayer_totals = ScoreTotals::default();
            let entries = source
                .deeds
                .iter()
                .filter_map(|id| report.per_deed_days.get(id))
                .flatten()
                .filter(|entry| days.contains(&entry.day));
            for entry in entries {
                prayer_totals.add(entry.value, entry.weight)?;
                habit_totals.add(entry.value, entry.weight)?;
            }
            if prayer_totals.due > 0 {
                per_prayer.push((source.prayer.clone(), prayer_totals.into_score()));
            }
        }
        if habit_totals.due > 0 {
            scores.push((
                habit.key.clone(),
                HabitScore {
                    score: habit_totals.into_score(),
                    per_prayer,
                },
            ));
        }
    }
    Ok(scores)
}
