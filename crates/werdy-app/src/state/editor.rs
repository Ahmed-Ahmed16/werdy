//! The deed editor: drafts, saving, archiving and deleting deeds.

use std::collections::BTreeSet;

use werdy_core::{
    Amount, CategoryKey, Deed, DeedId, DeedRule, MarkEntry, Schedule, SlotKey, Target, Weekday,
    WerdyDay, convert_mark_for_target, decrease_target_amount, delete_deed, increase_target_amount,
};
use werdy_store::{ClockTime, DeedName};

use super::AppState;

/// Editable fields. A new deed starts daily, at any time, with no target.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditorDraft {
    pub name: String,
    /// Name shown when editing began, including its translation.
    pub original_name: Option<String>,
    pub category: CategoryKey,
    pub slot: SlotKey,
    pub schedule: Schedule,
    pub target_enabled: bool,
    pub target_amount: Amount,
    pub target_unit: String,
    /// The target as typed by hand, read at save. `None` when not typed.
    pub target_typed: Option<String>,
    pub reminder: Option<ClockTime>,
    /// What the editor opened with, so a save writes only what the person
    /// changed. `None` for a new deed.
    pub(crate) opened: Option<Opened>,
}

/// The target after its minus or plus button. It steps from what was typed,
/// or from `amount` when that text is not an amount.
pub fn stepped_target(typed: Option<&str>, amount: Amount, up: bool) -> Amount {
    let from = typed_or(typed, amount).unwrap_or(amount);
    if up {
        increase_target_amount(from)
    } else {
        decrease_target_amount(from)
    }
}

/// The amount of a target field: what was typed in it, else `amount`.
fn typed_or(typed: Option<&str>, amount: Amount) -> Result<Amount, EditorError> {
    typed.map_or(Ok(amount), |text| {
        Amount::parse(text).ok_or(EditorError::TargetNotAmount)
    })
}

/// The values of a deed when its editor opened.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Opened {
    rule: DeedRule,
    name: String,
    reminder: Option<ClockTime>,
}

impl Default for EditorDraft {
    fn default() -> Self {
        Self {
            name: String::new(),
            original_name: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
            schedule: Schedule::EveryDay,
            target_enabled: false,
            target_amount: Amount::whole(1),
            target_unit: "times".to_owned(),
            target_typed: None,
            reminder: None,
            opened: None,
        }
    }
}

impl EditorDraft {
    pub fn weekdays(&mut self) {
        self.schedule = Schedule::Weekdays(BTreeSet::new());
    }

    pub fn toggle_weekday(&mut self, weekday: Weekday) {
        if let Schedule::Weekdays(days) = &mut self.schedule
            && !days.insert(weekday)
        {
            days.remove(&weekday);
        }
    }

    /// The minus or plus button of the target. It steps from what was typed,
    /// or from the last amount when that text is not one.
    pub fn step_target(&mut self, up: bool) {
        let typed = self.target_typed.take();
        self.target_amount = stepped_target(typed.as_deref(), self.target_amount, up);
    }

    pub(super) fn rule(&self) -> Result<DeedRule, EditorError> {
        if matches!(&self.schedule, Schedule::Weekdays(days) if days.is_empty()) {
            return Err(EditorError::NoWeekday);
        }
        let target = if self.target_enabled {
            let amount = typed_or(self.target_typed.as_deref(), self.target_amount)?;
            let target = Target::new(amount, &self.target_unit);
            Some(target.map_err(|_| EditorError::InvalidTarget)?)
        } else {
            None
        };
        Ok(DeedRule {
            schedule: self.schedule.clone(),
            target,
            category: self.category.clone(),
            slot: self.slot.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditorError {
    EmptyName,
    NameTooLong,
    NoWeekday,
    InvalidTarget,
    /// The typed target is not a number with up to two decimal places.
    TargetNotAmount,
    /// A target with a fraction for a unit that takes whole numbers.
    FractionTarget,
    MissingDeed,
    LockedDeed,
    StarterAlreadyTracked,
    RuleChange,
    DeleteNotConfirmed,
}

impl std::fmt::Display for EditorError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for EditorError {}

/// A change this screen made to a deed: a rule saved in the editor, with the
/// rule the editor opened with, an archive or a restore. Each goes onto the
/// stored deed, so what changed there meanwhile stays (#411, #567). Sync still
/// sends whole rules, so a phone that pushes late can win for a whole rule on
/// the server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum DeedEdit {
    Rule {
        day: WerdyDay,
        before: Box<DeedRule>,
        after: Box<DeedRule>,
    },
    Archive {
        day: WerdyDay,
        /// The screen also showed another active copy of this starter.
        duplicate: bool,
    },
    Restore {
        day: WerdyDay,
    },
}

impl DeedEdit {
    /// `deed` with this edit on it. A deed that now starts after the edit
    /// takes it from its first day.
    pub(super) fn apply_to(&self, deed: &Deed) -> Deed {
        let mut edited = deed.clone();
        match self {
            Self::Rule { day, before, after } => {
                let day = (*day).max(deed.created_on());
                return deed.with_field_edit(day, before, after).unwrap_or(edited);
            }
            // Refused when the deed is archived already, or was restored on a
            // later day. That change is newer, so it stays.
            Self::Archive { day, .. } => {
                edited.archive((*day).max(deed.created_on())).ok();
            }
            Self::Restore { day } => {
                if let Some(start) = deed.archived_from() {
                    // Cannot fail: the day is not before the archive start.
                    edited.restore((*day).max(start)).ok();
                }
            }
        }
        edited
    }

    /// Whether this edit goes onto the kept deed when duplicate repair has
    /// folded the edited copy into it. Archiving one of two copies on the
    /// screen removed a duplicate, which the repair has done already.
    pub(super) fn follows_a_fold(&self) -> bool {
        !matches!(
            self,
            Self::Archive {
                duplicate: true,
                ..
            }
        )
    }
}

/// One pending change to a deed until storage accepts it.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum DeedChange {
    Upsert {
        deed: Box<Deed>,
        name: DeedName,
        created: bool,
        /// This screen's edits, when nothing else is pending for this deed.
        /// Only these then go onto the stored deed. `None` writes `deed`.
        edits: Option<Vec<DeedEdit>>,
    },
    FridaySelectionEdit {
        before: Box<Deed>,
        after: Box<Deed>,
    },
    Delete,
}

impl AppState {
    /// The amount of a target field for `unit`: what was typed, else
    /// `amount`. A unit without decimals refuses a fraction rather than
    /// rounding it.
    pub fn read_target(
        &self,
        typed: Option<&str>,
        amount: Amount,
        unit: &str,
    ) -> Result<Amount, EditorError> {
        let amount = typed_or(typed, amount)?;
        if !amount.fits(self.places(unit)) {
            return Err(EditorError::FractionTarget);
        }
        Ok(amount)
    }

    /// Whether a target shows as a field to type in: for a unit with
    /// decimals, for a fraction that must be typed again, and once typed in.
    pub fn types_target(&self, typed: Option<&str>, amount: Amount, unit: &str) -> bool {
        typed.is_some() || self.places(unit) > 0 || amount.as_whole().is_none()
    }

    /// Returns the stored name of a deed.
    pub fn deed_name(&self, deed_id: DeedId) -> Option<&DeedName> {
        self.data.names.get(&deed_id)
    }

    pub fn draft_for(&self, id: DeedId) -> Option<EditorDraft> {
        let deed = self.data.deeds.iter().find(|deed| deed.id == id)?;
        let rule = deed.rule_on(self.today)?;
        let name = match self.data.names.get(&id)? {
            DeedName::Text(text) | DeedName::Key(text) => text.clone(),
        };
        let reminder = self.data.settings.reminders.deeds.get(&id).copied();
        Some(EditorDraft {
            target_typed: None,
            opened: Some(Opened {
                rule: rule.clone(),
                name: name.clone(),
                reminder,
            }),
            name,
            original_name: None,
            reminder,
            category: rule.category.clone(),
            slot: rule.slot.clone(),
            schedule: rule.schedule.clone(),
            target_enabled: rule.target.is_some(),
            target_amount: rule
                .target
                .as_ref()
                .map_or(Amount::whole(1), Target::amount),
            target_unit: rule
                .target
                .as_ref()
                .map_or_else(|| "times".to_owned(), |target| target.unit().to_owned()),
        })
    }

    pub(super) fn check_deed_editable(&self, id: DeedId) -> Result<(), EditorError> {
        if self.data.sync.cohort_locked_deeds.contains(&id) {
            return Err(EditorError::LockedDeed);
        }
        Ok(())
    }

    pub fn save_deed(
        &mut self,
        id: Option<DeedId>,
        draft: &EditorDraft,
    ) -> Result<DeedId, EditorError> {
        if let Some(id) = id {
            self.check_deed_editable(id)?;
        }
        let name = draft.name.trim();
        if name.is_empty() {
            return Err(EditorError::EmptyName);
        }
        if name.len() > werdy_sync::MAX_NAME_BYTES {
            return Err(EditorError::NameTooLong);
        }
        let rule = draft.rule()?;
        // A target left as it was stays, whatever its unit takes.
        let opened = draft.opened.as_ref();
        if let Some(target) = &rule.target
            && opened.and_then(|opened| opened.rule.target.as_ref()) != Some(target)
        {
            self.read_target(None, target.amount(), target.unit())?;
        }
        let created = id.is_none();
        let mut rule_changed = false;
        let mut edit = None;
        let id = if let Some(id) = id {
            let deed = self
                .data
                .deeds
                .iter_mut()
                .find(|deed| deed.id == id)
                .ok_or(EditorError::MissingDeed)?;
            let old_rule = deed.rule_on(self.today);
            // Keep what changed elsewhere since the editor opened.
            let rule = match (&draft.opened, old_rule) {
                (Some(opened), Some(current)) => {
                    edit = Some(DeedEdit::Rule {
                        day: self.today,
                        before: Box::new(opened.rule.clone()),
                        after: Box::new(rule.clone()),
                    });
                    current.with_edit(&opened.rule, &rule)
                }
                _ => rule,
            };
            if old_rule != Some(&rule) {
                let old_target = old_rule.and_then(|rule| rule.target.clone());
                let new_target = rule.target.clone();
                deed.change_rule(self.today, rule)
                    .map_err(|_| EditorError::RuleChange)?;
                rule_changed = true;
                if old_target.is_some() != new_target.is_some()
                    && let Some(entry) = self.data.marks.get(&(id, self.today)).copied()
                {
                    let places = new_target
                        .as_ref()
                        .map_or(0, |target| self.places(target.unit()));
                    let mark = convert_mark_for_target(
                        entry.mark,
                        old_target.as_ref(),
                        new_target.as_ref(),
                        places,
                    );
                    self.data.set_mark(
                        id,
                        self.today,
                        Some(MarkEntry::new(mark, self.today)),
                        crate::platform::change_time(),
                    );
                }
            }
            id
        } else {
            let id = self.data.next_deed_id();
            if id.0 <= self.data.last_deed_id
                || self.data.deleted_deeds.contains(&id)
                || self.data.deeds.iter().any(|deed| deed.id == id)
            {
                return Err(EditorError::RuleChange);
            }
            self.data.last_deed_id = id.0;
            self.data.deeds.push(Deed::new(id, self.today, rule));
            id
        };
        // The screen shows a translated name; `draft_for` alone does not.
        let shown = draft
            .original_name
            .as_deref()
            .map(str::trim)
            .or_else(|| draft.opened.as_ref().map(|opened| opened.name.as_str()));
        let name = match self.data.names.get(&id) {
            Some(current) if shown == Some(name) => current.clone(),
            Some(DeedName::Key(key)) if key == name => DeedName::Key(key.clone()),
            _ => DeedName::Text(name.to_owned()),
        };
        let created = created
            || matches!(
                self.deed_changes.get(&id),
                Some(DeedChange::Upsert { created: true, .. })
            );
        if self.data.names.get(&id) != Some(&name) {
            self.data.names.insert(id, name.clone());
            if !created {
                self.renamed_deeds.insert(id, name.clone());
            }
        }
        let reminder_touched = draft
            .opened
            .as_ref()
            .is_none_or(|opened| opened.reminder != draft.reminder);
        if reminder_touched
            && self.data.settings.reminders.deeds.get(&id).copied() != draft.reminder
        {
            self.set_deed_reminder(id, draft.reminder);
        }
        if created || rule_changed {
            self.record_change(id, created, edit);
        }
        Ok(id)
    }

    pub fn archive_deed(&mut self, id: DeedId) -> Result<(), EditorError> {
        self.check_deed_editable(id)?;
        // Read before the archive: whether this removes one of two copies.
        let duplicate = self.starter_restore_conflicts(id);
        let deed = self
            .data
            .deeds
            .iter_mut()
            .find(|deed| deed.id == id)
            .ok_or(EditorError::MissingDeed)?;
        deed.archive(self.today)
            .map_err(|_| EditorError::RuleChange)?;
        let day = self.today;
        self.record_change(id, false, Some(DeedEdit::Archive { day, duplicate }));
        Ok(())
    }

    pub fn restore_deed(&mut self, id: DeedId) -> Result<(), EditorError> {
        self.check_deed_editable(id)?;
        if self.starter_restore_conflicts(id) {
            return Err(EditorError::StarterAlreadyTracked);
        }
        let deed = self
            .data
            .deeds
            .iter_mut()
            .find(|deed| deed.id == id)
            .ok_or(EditorError::MissingDeed)?;
        deed.restore(self.today)
            .map_err(|_| EditorError::RuleChange)?;
        let day = self.today;
        self.record_change(id, false, Some(DeedEdit::Restore { day }));
        Ok(())
    }

    pub(super) fn is_support_deed(&self, id: DeedId) -> bool {
        self.data
            .sync
            .deed_keys
            .get(&id)
            .is_some_and(|key| key.install.starts_with(werdy_store::WATCHER_INSTALL_PREFIX))
    }

    /// A restored starter would count beside another active copy of the same
    /// starter until the next sync. The server gives personal copies the
    /// shared days, but a local edit to a Support header would be sent as
    /// the owner's intent, so both directions are refused on the device.
    /// A copy that starts on a later day, or whose past archive ends on a
    /// later day, counts too, since the day can change before the next sync.
    pub(super) fn starter_restore_conflicts(&self, id: DeedId) -> bool {
        let Some(key) = self.data.setup.starter_keys.get(&id) else {
            return false;
        };
        self.data.deeds.iter().any(|deed| {
            deed.id != id
                && self.data.setup.starter_keys.get(&deed.id) == Some(key)
                && deed.is_active_on_or_after(self.today)
        })
    }

    pub fn delete_deed_confirmed(
        &mut self,
        id: DeedId,
        confirmed: bool,
    ) -> Result<(), EditorError> {
        if !confirmed {
            return Err(EditorError::DeleteNotConfirmed);
        }
        self.check_deed_editable(id)?;
        if !self.data.deeds.iter().any(|deed| deed.id == id) {
            return Err(EditorError::MissingDeed);
        }
        let unsaved = matches!(
            self.deed_changes.get(&id),
            Some(DeedChange::Upsert { created: true, .. })
        );
        let data = &mut *self.data;
        delete_deed(&mut data.deeds, &mut data.marks, id);
        self.set_deed_reminder(id, None);
        self.invalidate_kept_days();
        self.data.names.remove(&id);
        self.renamed_deeds.remove(&id);
        self.data.setup.starter_keys.remove(&id);
        self.data.setup.friday_upgrade_handled.remove(&id);
        self.data
            .mark_revisions
            .retain(|(deed_id, _), _| *deed_id != id);
        self.data
            .cleared_marks
            .retain(|(deed_id, _), _| *deed_id != id);
        if unsaved {
            self.deed_changes.remove(&id);
        } else {
            self.data.deleted_deeds.insert(id);
            self.deed_changes.insert(id, DeedChange::Delete);
        }
        Ok(())
    }

    /// Records the whole deed for the next save.
    pub(super) fn record_upsert(&mut self, id: DeedId) {
        self.record_change(id, false, None);
    }

    /// Records a change for the next save: as `edit` on the stored deed while
    /// only such edits wait for it, otherwise as the whole deed.
    fn record_change(&mut self, id: DeedId, created: bool, edit: Option<DeedEdit>) {
        let created = created
            || matches!(
                self.deed_changes.get(&id),
                Some(DeedChange::Upsert { created: true, .. })
            );
        let edits = match (self.deed_changes.get(&id), edit) {
            (None, Some(edit)) => Some(vec![edit]),
            (
                Some(DeedChange::Upsert {
                    edits: Some(earlier),
                    ..
                }),
                Some(edit),
            ) => Some(earlier.iter().cloned().chain([edit]).collect()),
            _ => None,
        };
        if let Some(deed) = self.data.deeds.iter().find(|deed| deed.id == id)
            && let Some(name) = self.data.names.get(&id)
        {
            self.deed_changes.insert(
                id,
                DeedChange::Upsert {
                    deed: Box::new(deed.clone()),
                    name: name.clone(),
                    created,
                    edits,
                },
            );
        }
    }
}
