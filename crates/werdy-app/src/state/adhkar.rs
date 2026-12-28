//! The deeds a list of adhkar can mark (issue #528).

use werdy_core::{Amount, DeedId, Mark, Target, WerdyDay, daily_sheet};
use werdy_data::adhkar::List;

use super::{AppState, Tap, is_on, is_on_counted};

/// One row of today's sheet that a list can mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offered {
    pub deed: DeedId,
    pub mark: Option<Mark>,
    /// The count that means done, for a counted deed.
    pub target: Option<Amount>,
}

impl Offered {
    pub fn is_done(&self) -> bool {
        match self.target {
            Some(target) => is_on_counted(self.mark, Tap::Done, target),
            None => is_on(self.mark, Tap::Done),
        }
    }
}

impl AppState {
    /// The rows of today's sheet whose starter key the list names. An archived
    /// deed, or one not due today, has no row.
    pub fn adhkar_offer(&self, list: &List) -> Vec<Offered> {
        let sheet = daily_sheet(
            &self.sheet_deeds(),
            &self.data.marks,
            self.today,
            &self.slot_order,
            self.data.settings.calendar.clone(),
        );
        sheet
            .slots
            .iter()
            .flat_map(|slot| &slot.rows)
            .filter(|row| {
                let key = self.data.setup.starter_keys.get(&row.deed_id);
                key.is_some_and(|key| list.deeds.contains(key))
            })
            .map(|row| Offered {
                deed: row.deed_id,
                mark: row.mark,
                target: row.target.as_ref().map(Target::amount),
            })
            .collect()
    }

    /// Marks every open row of the list done. It does nothing unless `day`, the
    /// day the list was read on, is still today.
    pub fn mark_adhkar_done(&mut self, list: &List, day: WerdyDay) {
        if day != self.today {
            return;
        }
        self.show_today();
        for row in self.adhkar_offer(list) {
            if !row.is_done() {
                let done = row.target.map_or(Mark::Done, Mark::Count);
                self.set_mark(row.deed, Some(done));
            }
        }
    }
}
