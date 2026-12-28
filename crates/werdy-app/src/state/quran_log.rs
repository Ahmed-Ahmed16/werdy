//! Logging on the Quran page (#530): what a log does to the day's deeds,
//! undo and delete, a count behind its logs, and the plan.

use werdy_core::{
    Amount, DeedId, Direction, Fill, HalfAyahs, LogFill, Mark, MarkEntry, PagesDeed, QuranLog,
    QuranLogEntry, QuranLogId, QuranLogKind, Target, WerdyDay, count_behind_logs, daily_sheet,
    fill, mark_after_delete, out_of_reach,
};
use werdy_data::quran::{Choice, Quran};
use werdy_store::{QuranPlan, Store};

use super::{AppState, EditorError, SaveStatus};
use crate::quran;

/// The deed a log fills.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Job {
    Memorise,
    Revise,
    Reading,
}

/// Something a person is about to log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewLog {
    /// Memorised or revised.
    pub kind: QuranLogKind,
    pub ranges: HalfAyahs,
    /// Today or yesterday.
    pub day: WerdyDay,
    /// Counted as Quran reading too.
    pub reading: bool,
}

/// What a log does to one deed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Fill(Fill),
    /// The deed is not on that day's sheet.
    NotThatDay,
    /// There is no such deed.
    NoDeed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Line {
    pub job: Job,
    pub deed: Option<DeedId>,
    pub effect: Effect,
}

/// A mark a log wrote, to put the one before it back.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Written {
    deed: DeedId,
    before: Option<MarkEntry>,
    after: Option<MarkEntry>,
}

/// What undo needs, right after a confirm.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    pub id: QuranLogId,
    day: WerdyDay,
    marks: Vec<Written>,
}

/// What deleting a log does to one deed it filled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Removal {
    pub deed: DeedId,
    /// The mark now and the mark after, or `None` when the deed is not on
    /// that day's sheet, so only the log goes.
    pub change: Option<(Mark, Option<Mark>)>,
}

/// A deed that counts less today than today's logs filled it with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Behind {
    pub deed: DeedId,
    pub count: Amount,
    pub logged: Amount,
}

/// The plan as the page shows it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanView {
    pub direction: String,
    /// `None` while new memorisation is paused.
    pub new: Option<Amount>,
    pub revise: Amount,
}

impl Job {
    /// The key of the starter deed this job fills.
    fn key(self, data: &Quran) -> &str {
        let deeds = &data.page.deeds;
        match self {
            Self::Memorise => &deeds.memorise,
            Self::Revise => &deeds.revise,
            Self::Reading => &deeds.reading,
        }
    }
}

/// The order a direction key stands for.
fn order_of(data: &Quran, key: &str) -> Option<Direction> {
    let mut choices = data.page.directions.iter();
    choices
        .find(|choice| choice.key == key)
        .map(|choice| choice.order)
}

/// The direction of a person nothing else is known of.
pub fn default_direction(data: &Quran) -> Direction {
    order_of(data, &data.page.default_direction).unwrap_or(Direction::FromEnd)
}

/// A random id for a new log, never the "before" one.
fn new_log_id() -> Option<QuranLogId> {
    let mut bytes = [0; 16];
    getrandom::getrandom(&mut bytes).ok()?;
    let id = QuranLogId(u128::from_le_bytes(bytes));
    (id.0 > u128::from(u64::MAX)).then_some(id)
}

impl AppState {
    /// The deed this job fills: the copy in use, or else one removed earlier.
    pub fn quran_deed(&self, job: Job) -> Option<DeedId> {
        let key = job.key(quran::data()?);
        let deeds: Vec<_> = (self.data.deeds.iter())
            .filter(|deed| {
                self.data
                    .setup
                    .starter_keys
                    .get(&deed.id)
                    .is_some_and(|own| own == key)
            })
            .collect();
        let in_use = deeds.iter().find(|deed| !deed.is_archived_on(self.today));
        in_use.or(deeds.first()).map(|deed| deed.id)
    }

    /// The target of a deed on the sheet of `day`, or `None` when that sheet
    /// does not hold the deed.
    fn target_on_sheet(&self, id: DeedId, day: WerdyDay) -> Option<Option<Target>> {
        let sheet = daily_sheet(
            &self.sheet_deeds_on(day),
            &self.data.marks,
            day,
            &self.slot_order,
            self.data.settings.calendar.clone(),
        );
        let mut rows = sheet.slots.into_iter().flat_map(|slot| slot.rows);
        rows.find(|row| row.deed_id == id).map(|row| row.target)
    }

    fn pages_deed<'a>(&self, target: Option<&'a Target>, data: &'a Quran) -> PagesDeed<'a> {
        PagesDeed {
            target,
            unit: &data.page.page_unit,
            places: self.places(&data.page.page_unit),
        }
    }

    fn mark_on(&self, deed: DeedId, day: WerdyDay) -> Option<Mark> {
        self.data.marks.get(&(deed, day)).map(|entry| entry.mark)
    }

    fn quran_entry(&self, id: QuranLogId) -> Option<&QuranLogEntry> {
        self.data.quran_logs.iter().find(|entry| entry.id() == id)
    }

    /// Whether a log can be entered for `day`: today or yesterday.
    fn can_log_on(&self, day: WerdyDay) -> bool {
        day == self.today
            || self
                .today
                .previous()
                .is_ok_and(|yesterday| day == yesterday)
    }

    /// Whether `day` has a Quran reading deed to count a log for.
    pub fn quran_reading_on(&self, day: WerdyDay) -> bool {
        let deed = self.quran_deed(Job::Reading);
        deed.is_some_and(|deed| self.target_on_sheet(deed, day).is_some())
    }

    /// What confirming `log` does to each deed, before it is done.
    pub fn quran_lines(&self, log: &NewLog) -> Vec<Line> {
        let job = match log.kind {
            QuranLogKind::Memorised => Job::Memorise,
            QuranLogKind::Revised => Job::Revise,
            QuranLogKind::Before => return Vec::new(),
        };
        let Some(data) = quran::data() else {
            return Vec::new();
        };
        let pages = data.mushaf.log_amount(&log.ranges);
        let jobs = [Some(job), log.reading.then_some(Job::Reading)];
        let line = |job| {
            let deed = self.quran_deed(job);
            let effect = match deed.map(|id| (id, self.target_on_sheet(id, log.day))) {
                None => Effect::NoDeed,
                Some((_, None)) => Effect::NotThatDay,
                Some((id, Some(target))) => Effect::Fill(fill(
                    self.mark_on(id, log.day),
                    self.pages_deed(target.as_ref(), data),
                    pages,
                    data.mushaf
                        .filled_by_logs(&self.data.quran_logs, id, log.day),
                )),
            };
            Line { job, deed, effect }
        };
        jobs.into_iter().flatten().map(line).collect()
    }

    /// Saves a confirmed log and fills the deeds of its day. The caller saves
    /// the records. `None` when nothing was written.
    pub fn log_quran(&mut self, store: &dyn Store, log: &NewLog) -> Option<Undo> {
        if !self.read_newest(store) || !self.can_log_on(log.day) {
            return None;
        }
        let id = new_log_id()?;
        let (mut marks, mut filled) = (Vec::new(), Vec::new());
        for line in self.quran_lines(log) {
            let (Some(deed), Effect::Fill(fill)) = (line.deed, line.effect) else {
                continue;
            };
            if fill.lists() {
                filled.push(deed);
            }
            if let Some(mark) = fill.mark() {
                marks.push(Written {
                    deed,
                    before: self.data.marks.get(&(deed, log.day)).copied(),
                    after: Some(MarkEntry::new(mark, self.today)),
                });
            }
        }
        let saved = QuranLog {
            kind: log.kind,
            day: Some(log.day),
            ranges: log.ranges.clone(),
        };
        let entry = QuranLogEntry::new(id, saved, filled, self.today).ok()?;
        let now = crate::platform::change_time();
        if self.data.set_quran_log(id, Some(entry), now).is_err() {
            self.save_status = SaveStatus::SaveFailed;
            return None;
        }
        for written in &marks {
            self.write_mark(written.deed, log.day, written.after);
        }
        Some(Undo {
            id,
            day: log.day,
            marks,
        })
    }

    /// Takes a log back right after its confirm. A mark nothing changed since
    /// returns exactly as it was; a changed one loses the log's pages.
    pub fn undo_quran(&mut self, store: &dyn Store, undo: &Undo) {
        if !self.read_newest(store) || self.quran_entry(undo.id).is_none() {
            return;
        }
        let removals = self.quran_removals(undo.id);
        if !self.drop_quran_log(undo.id) {
            return;
        }
        let mut restored = Vec::new();
        for written in &undo.marks {
            let now = self.mark_on(written.deed, undo.day);
            // A done mark another log of the day also counts for stays.
            let shared = now == Some(Mark::Done) && self.listed_on(written.deed, undo.day);
            if !shared && now == written.after.map(|entry| entry.mark) {
                self.write_mark(written.deed, undo.day, written.before);
                restored.push(written.deed);
            }
        }
        // Whatever changed since loses this log's part, as a delete does.
        for removal in removals {
            if let Some((_, after)) = removal.change
                && !restored.contains(&removal.deed)
            {
                self.rewrite_mark(removal.deed, undo.day, after);
            }
        }
    }

    /// Whether a log of `day` lists `deed` as filled by it.
    fn listed_on(&self, deed: DeedId, day: WerdyDay) -> bool {
        let mut logs = self.data.quran_logs.iter();
        logs.any(|entry| entry.log().day == Some(day) && entry.filled().contains(&deed))
    }

    /// What deleting a log does to the deeds it filled, when it changes any.
    pub fn quran_removals(&self, id: QuranLogId) -> Vec<Removal> {
        let (Some(data), Some(entry)) = (quran::data(), self.quran_entry(id)) else {
            return Vec::new();
        };
        let Some(day) = entry.log().day else {
            return Vec::new();
        };
        let pages = data.mushaf.log_amount(&entry.log().ranges);
        let removal = |&deed: &DeedId| {
            let Some(target) = self.target_on_sheet(deed, day) else {
                return Some(Removal { deed, change: None });
            };
            let mark = self.mark_on(deed, day)?;
            // All of the day's logs, the one going included.
            let logged = data
                .mushaf
                .filled_by_logs(&self.data.quran_logs, deed, day)
                .unwrap_or(Amount::ZERO);
            let pages_deed = self.pages_deed(target.as_ref(), data);
            if out_of_reach(Some(mark), pages_deed, logged) {
                return None;
            }
            let fill = match mark {
                Mark::Count(_) => LogFill::Pages(pages),
                _ => LogFill::Done {
                    another_remains: self.data.quran_logs.iter().any(|other| {
                        other.id() != id
                            && other.log().day == Some(day)
                            && other.filled().contains(&deed)
                    }),
                },
            };
            let after = mark_after_delete(mark, fill);
            (after != Some(mark)).then_some(Removal {
                deed,
                change: Some((mark, after)),
            })
        };
        entry.filled().iter().filter_map(removal).collect()
    }

    /// Deletes a log and takes its pages off the deeds it filled.
    pub fn delete_quran(&mut self, store: &dyn Store, id: QuranLogId) {
        if !self.read_newest(store) {
            return;
        }
        let Some(day) = self.quran_entry(id).and_then(|entry| entry.log().day) else {
            return;
        };
        let removals = self.quran_removals(id);
        if !self.drop_quran_log(id) {
            return;
        }
        for removal in removals {
            if let Some((_, after)) = removal.change {
                self.rewrite_mark(removal.deed, day, after);
            }
        }
    }

    fn drop_quran_log(&mut self, id: QuranLogId) -> bool {
        let now = crate::platform::change_time();
        let dropped = self.data.set_quran_log(id, None, now).is_ok();
        if !dropped {
            self.save_status = SaveStatus::SaveFailed;
        }
        dropped
    }

    /// Changes what a mark says and keeps the day it was entered.
    fn rewrite_mark(&mut self, deed: DeedId, day: WerdyDay, mark: Option<Mark>) {
        let entered = self.data.marks.get(&(deed, day));
        let entered = entered.map_or(self.today, |entry| entry.entered_on);
        self.write_mark(deed, day, mark.map(|mark| MarkEntry::new(mark, entered)));
    }

    /// The deeds that count less today than today's logs filled them with.
    pub fn quran_behind(&self) -> Vec<Behind> {
        let Some(data) = quran::data() else {
            return Vec::new();
        };
        let mut deeds: Vec<DeedId> = (self.data.quran_logs.iter())
            .filter(|entry| entry.log().day == Some(self.today))
            .flat_map(|entry| entry.filled().iter().copied())
            .collect();
        deeds.sort_unstable();
        deeds.dedup();
        let behind = |deed| {
            let target = self.target_on_sheet(deed, self.today)?;
            let logged = data
                .mushaf
                .filled_by_logs(&self.data.quran_logs, deed, self.today)?;
            let mark = self.mark_on(deed, self.today);
            let count = count_behind_logs(mark, self.pages_deed(target.as_ref(), data), logged)?;
            Some(Behind {
                deed,
                count,
                logged,
            })
        };
        deeds.into_iter().filter_map(behind).collect()
    }

    /// Makes a deed's count what today's logs add up to, when asked.
    pub fn make_count(&mut self, store: &dyn Store, deed: DeedId) {
        if !self.read_newest(store) {
            return;
        }
        if let Some(behind) = self.quran_behind().iter().find(|one| one.deed == deed) {
            let entry = MarkEntry::new(Mark::Count(behind.logged), self.today);
            self.write_mark(deed, self.today, Some(entry));
        }
    }

    /// The direction the person memorises in: the plan's, or else what their
    /// answer about before werdy shows.
    pub fn quran_direction(&self) -> Direction {
        let Some(data) = quran::data() else {
            return Direction::FromEnd;
        };
        let planned = self.data.settings.quran_plan.direction.as_deref();
        planned
            .and_then(|key| order_of(data, key))
            .unwrap_or_else(|| {
                let default = default_direction(data);
                self.memorised_before().map_or(default, |saved| {
                    data.mushaf.memorised_direction(saved, default)
                })
            })
    }

    /// The plan: the direction and the two deeds' pages targets, or the
    /// defaults of the data where there is none.
    pub fn quran_plan_view(&self) -> PlanView {
        let plan = &self.data.settings.quran_plan;
        let data = quran::data();
        let amount = |job, default: Option<Choice>| {
            let deed = self.quran_deed(job);
            let target = deed
                .and_then(|id| self.data.deeds.iter().find(|deed| deed.id == id))
                .and_then(|deed| deed.rule_on(self.today))
                .and_then(|rule| rule.target.as_ref())
                .filter(|target| data.is_some_and(|data| target.unit() == data.page.page_unit));
            let unset = match default {
                Some(Choice::Pages(amount)) => amount,
                _ => Amount::ZERO,
            };
            target.map_or(unset, |target| target.amount())
        };
        let new = amount(Job::Memorise, data.map(|data| data.page.default_new));
        PlanView {
            direction: plan.direction.clone().unwrap_or_else(|| {
                let shown = self.quran_direction();
                let mut choices = data.into_iter().flat_map(|data| &data.page.directions);
                let key = choices.find(|choice| choice.order == shown);
                key.map_or_else(String::new, |choice| choice.key.clone())
            }),
            new: (!plan.new_paused).then_some(new),
            revise: amount(Job::Revise, data.map(|data| data.page.default_revise)),
        }
    }

    /// Saves what was changed on the plan sheet since it opened with
    /// `opened`, adding a missing deed. A newer value of anything else, from
    /// another tab or phone, stays. Nothing changes when any part cannot be
    /// saved.
    pub fn save_quran_plan(
        &mut self,
        store: &dyn Store,
        opened: &PlanView,
        plan: &PlanView,
    ) -> bool {
        if !self.read_newest(store) {
            return false;
        }
        let previous = self.clone();
        let saved = self.apply_quran_plan(opened, plan).is_ok();
        if !saved {
            *self = previous;
        }
        saved
    }

    fn apply_quran_plan(&mut self, opened: &PlanView, plan: &PlanView) -> Result<(), EditorError> {
        let data = quran::data().ok_or(EditorError::RuleChange)?;
        let newest = self.data.settings.quran_plan.clone();
        let first = newest.direction.is_none();
        let new_paused = if first || plan.new.is_none() != opened.new.is_none() {
            plan.new.is_none()
        } else {
            newest.new_paused
        };
        let amounts = [
            (
                Job::Memorise,
                plan.new.filter(|_| !new_paused),
                plan.new != opened.new,
            ),
            (Job::Revise, Some(plan.revise), plan.revise != opened.revise),
        ];
        for (job, amount, changed) in amounts {
            let Some(amount) = amount else { continue };
            // A deed that is missing or has no pages target gets one too.
            if changed || self.plan_target(job, data).is_none() {
                self.set_plan_target(job, amount, data)?;
            }
        }
        let direction = match newest.direction {
            Some(newest) if plan.direction == opened.direction => newest,
            _ => plan.direction.clone(),
        };
        let value = QuranPlan {
            direction: Some(direction),
            new_paused,
        };
        if self.data.settings.quran_plan != value {
            self.data.settings.quran_plan = value.clone();
            self.pending_settings.quran_plan = Some(value);
        }
        Ok(())
    }

    /// The pages target today of the deed a job fills, while it is in use.
    fn plan_target(&self, job: Job, data: &Quran) -> Option<Amount> {
        let id = self.quran_deed(job)?;
        let deed = (self.data.deeds.iter())
            .find(|deed| deed.id == id && !deed.is_archived_on(self.today))?;
        let target = deed.rule_on(self.today)?.target.as_ref()?;
        (target.unit() == data.page.page_unit).then_some(target.amount())
    }

    fn set_plan_target(
        &mut self,
        job: Job,
        amount: Amount,
        data: &Quran,
    ) -> Result<(), EditorError> {
        let id = self.plan_deed(job, data)?;
        if self.data.sync.cohort_locked_deeds.contains(&id) {
            return Ok(());
        }
        let mut draft = self.draft_for(id).ok_or(EditorError::MissingDeed)?;
        if draft.target_enabled
            && draft.target_amount == amount
            && draft.target_unit == data.page.page_unit
        {
            return Ok(());
        }
        // A done mark that today's logs made would become the whole target,
        // so it becomes what they add up to instead.
        let logged = (!draft.target_enabled && self.mark_on(id, self.today) == Some(Mark::Done))
            .then(|| {
                data.mushaf
                    .filled_by_logs(&self.data.quran_logs, id, self.today)
            })
            .flatten();
        draft.target_enabled = true;
        draft.target_amount = amount;
        draft.target_unit.clone_from(&data.page.page_unit);
        self.save_deed(Some(id), &draft)?;
        if let Some(logged) = logged {
            self.rewrite_mark(id, self.today, Some(Mark::Count(logged)));
        }
        Ok(())
    }

    /// The deed a plan amount goes to, restored or added when missing.
    fn plan_deed(&mut self, job: Job, data: &Quran) -> Result<DeedId, EditorError> {
        if let Some(id) = self.quran_deed(job) {
            let removed = (self.data.deeds.iter())
                .any(|deed| deed.id == id && deed.is_archived_on(self.today));
            if removed {
                self.restore_deed(id)?;
            }
            return Ok(id);
        }
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        let key = job.key(data);
        let id = crate::starter::add_starter_deed(&mut self.data, catalog, key, self.today)
            .ok_or(EditorError::RuleChange)?;
        if self.data.setup.first_run_complete {
            self.join_sign_up_window(&[id]);
        }
        self.record_new_starter(id)?;
        Ok(id)
    }
}
