//! Data migrations for saved sheets: recognising old prayer deeds, moving
//! level deeds into their groups, and the Friday (Jumuah) starter rules.
//! Moved out of `starter.rs`, which keeps catalog lookups and set selection
//! (#450).

use std::collections::{BTreeMap, BTreeSet};
use werdy_core::{Deed, DeedId, DeedRule, Mark, MarkEntry, Schedule, SlotKey, Weekday, WerdyDay};
use werdy_data::Catalog;
use werdy_store::{DeedName, OwnerData, WATCHER_INSTALL_PREFIX};
const JUMUAH_GROUP: &str = "jumuah";

use super::{add_starter_deed, is_binary_congregation};

/// Recognise prayer deeds from saved sheets made before set identities existed.
pub fn migrate_legacy_prayers(data: &mut OwnerData) -> bool {
    let Ok(catalog) = crate::editor_data::catalog() else {
        return false;
    };
    let mut prayer_keys = catalog.fard_prayers.iter().map(|prayer| &prayer.on_time);
    let mut changed = false;
    for deed in &data.deeds {
        if data.setup.starter_keys.contains_key(&deed.id) {
            continue;
        }
        let Some(DeedName::Key(name)) = data.names.get(&deed.id) else {
            continue;
        };
        if let Some(key) = prayer_keys.clone().find(|key| {
            catalog.deed(key).is_some_and(|catalog_deed| {
                catalog_deed
                    .name
                    .strip_prefix("deed-")
                    .is_some_and(|stem| name == &format!("starter-{stem}"))
            })
        }) {
            data.setup.starter_keys.insert(deed.id, key.clone());
            changed = true;
        }
    }
    if changed
        && prayer_keys.all(|key| data.setup.starter_keys.values().any(|stored| stored == key))
    {
        data.setup.chosen_sets.insert("five_prayers".to_owned());
    }
    changed
}

/// Moves each level deed that has always sat in any time to its group
/// (decision 0045). Past days keep any time (0020). Rule history carries
/// another phone's placement. The local marker also covers same day edits,
/// which replace that day's rule and can erase the previous placement.
/// Returns the moved deeds.
pub fn move_level_deeds_to_groups(
    data: &mut OwnerData,
    catalog: &Catalog,
    today: werdy_core::WerdyDay,
    held_deed_ids: &BTreeSet<DeedId>,
) -> Vec<DeedId> {
    // A held copy can have an earlier edit that still needs to fold into the kept deed.
    let held_starter_keys: BTreeSet<_> = held_deed_ids
        .iter()
        .filter_map(|id| data.setup.starter_keys.get(id))
        .collect();
    let mut moved = Vec::new();
    for deed in &mut data.deeds {
        if held_deed_ids.contains(&deed.id)
            || data.setup.level_group_move_handled.contains(&deed.id)
        {
            continue;
        }
        let Some(group) = data
            .setup
            .starter_keys
            .get(&deed.id)
            .filter(|key| !held_starter_keys.contains(key))
            .and_then(|key| catalog.group_of(key))
            .filter(|group| *group != JUMUAH_GROUP)
        else {
            continue;
        };
        let placed_by_owner = deed
            .rule_versions()
            .any(|(_, rule)| rule.slot.0 != "any_time");
        let Some(mut rule) = deed.rule_on(today).cloned().filter(|_| !placed_by_owner) else {
            continue;
        };
        rule.slot = SlotKey::new(group);
        if deed.change_rule(today, rule).is_ok() {
            data.setup.level_group_move_handled.insert(deed.id);
            moved.push(deed.id);
        }
    }
    moved
}

/// Deeds changed by the Friday starter rules, for the caller to save and sync.
#[derive(Default)]
pub struct FridayChanges {
    /// Existing deeds edited or restored by the Friday rules.
    pub edited: Vec<DeedId>,
    /// New Jumuah deeds added to replace Dhuhr deeds on Friday.
    pub created: Vec<DeedId>,
}

/// The selected keys and ordinary deed changes from a set selection.
pub(crate) struct FridaySelection<'a> {
    /// Starter keys still wanted after the selection, including replacement keys.
    pub wanted: &'a BTreeSet<String>,
    /// Ordinary deeds added or restored during this selection.
    pub activated: &'a BTreeSet<DeedId>,
    /// Starter keys waiting for a duplicate merge.
    pub held_keys: &'a BTreeSet<String>,
}

/// Applies the Friday starter rules while preserving marks on an open Friday.
pub fn apply_friday_jumuah(
    data: &mut OwnerData,
    catalog: &Catalog,
    today: WerdyDay,
    held_deed_ids: &BTreeSet<DeedId>,
) -> FridayChanges {
    // A held copy can have an earlier edit that still needs to fold into the kept deed.
    let held_keys = held_deed_ids
        .iter()
        .filter_map(|id| data.setup.starter_keys.get(id).cloned())
        .collect();
    let changes = apply_friday_rules(data, catalog, today, &held_keys, None).unwrap_or_default();
    if !data.setup.first_run_complete {
        data.setup.first_run.setup_deed_ids.extend(&changes.created);
    }
    changes
}

/// Applies the Friday rules after the ordinary set changes.
/// Returns `None` when the caller must roll those changes back.
pub(crate) fn apply_selected_friday_jumuah(
    data: &mut OwnerData,
    catalog: &Catalog,
    today: WerdyDay,
    selection: FridaySelection<'_>,
) -> Option<FridayChanges> {
    apply_friday_rules(data, catalog, today, selection.held_keys, Some(selection))
}

fn apply_friday_rules(
    data: &mut OwnerData,
    catalog: &Catalog,
    today: WerdyDay,
    held_keys: &BTreeSet<String>,
    selection: Option<FridaySelection<'_>>,
) -> Option<FridayChanges> {
    let update = FridayUpdate {
        catalog,
        today,
        selection,
        held_keys,
    };
    let mut changes = FridayChanges::default();
    for entry in &catalog.friday.adds {
        let applied = update.apply_pair(data, entry, &mut changes);
        if update.selection.is_some() {
            applied?;
        }
    }
    update.edit_unpaired_deeds(data, &mut changes);
    let edited: BTreeSet<_> = changes.edited.into_iter().collect();
    changes.edited = data
        .deeds
        .iter()
        .map(|deed| deed.id)
        .filter(|id| edited.contains(id))
        .collect();
    Some(changes)
}

struct FridayUpdate<'a> {
    catalog: &'a Catalog,
    today: WerdyDay,
    selection: Option<FridaySelection<'a>>,
    held_keys: &'a BTreeSet<String>,
}

impl FridayUpdate<'_> {
    fn apply_pair(
        &self,
        data: &mut OwnerData,
        entry: &werdy_data::FridayAddition,
        changes: &mut FridayChanges,
    ) -> Option<()> {
        if self
            .selection
            .as_ref()
            .is_some_and(|selection| !selection.wanted.contains(&entry.deed))
            || self.held_keys.contains(&entry.deed)
            || entry
                .for_deeds
                .iter()
                .any(|key| self.held_keys.contains(key))
        {
            return Some(());
        }

        let sources: Vec<_> = data
            .deeds
            .iter()
            .enumerate()
            .filter_map(|(index, deed)| {
                let key = data.setup.starter_keys.get(&deed.id)?;
                (!data.deleted_deeds.contains(&deed.id) && entry.for_deeds.contains(key))
                    .then_some((index, deed, key.as_str()))
            })
            .collect();
        let replacement = self.existing_replacement(data, &entry.deed);
        let day = self.pair_start(data, &sources, replacement);
        // With both marked, keep both due. The prayer grid takes the first due
        // congregation in catalog order, so marked Dhuhr congregation precedes Jumuah.
        let marked_replacement_due = self.today.weekday() == Weekday::Friday
            && replacement.is_some_and(|index| {
                let deed = &data.deeds[index];
                self.due_today(data, deed) && data.marks.contains_key(&(deed.id, self.today))
            });
        let mut edits = Vec::new();
        let mut hid_source = false;
        let mut source_keeps_friday = false;
        let mut source_due_today = false;
        let mut restored_source_due_today = false;
        for (index, deed, key) in sources {
            let source_day =
                if marked_replacement_due && !data.marks.contains_key(&(deed.id, self.today)) {
                    self.today
                } else {
                    day
                };
            let revised = self.edit_source(data, deed, key, source_day);
            let effective = revised.as_ref().map_or(deed, |(revised, _)| revised);
            source_keeps_friday |= source_can_count_on_friday(effective, day);
            let due_today = self.due_today(data, effective);
            source_due_today |= due_today;
            restored_source_due_today |= due_today
                && self
                    .selection
                    .as_ref()
                    .is_some_and(|selection| selection.activated.contains(&deed.id));
            if let Some((deed, hidden)) = revised {
                hid_source |= hidden;
                edits.push((index, deed, hidden));
            }
        }

        if let Some(index) = replacement {
            let deed = &data.deeds[index];
            if self.selection.is_some() && !deed.is_active_on_or_after(self.today) {
                if source_keeps_friday
                    || !deed.is_archived_on(self.today)
                    || !friday_editable(data, deed.id)
                {
                    return Some(());
                }
                let mut restored = deed.clone();
                restored.restore(day).ok()?;
                edits.push((index, restored, false));
            } else if !marked_replacement_due
                && self.today.weekday() == Weekday::Friday
                && source_due_today
                && self.due_today(data, deed)
            {
                if day != self.today && !source_keeps_friday && friday_editable(data, deed.id) {
                    edits.push((index, skip_open_friday(deed, self.today, day)?, false));
                } else if restored_source_due_today {
                    return None;
                }
            }
        } else if self.selection.is_some() || hid_source {
            if source_keeps_friday {
                return Some(());
            }
            let id = add_starter_deed(data, self.catalog, &entry.deed, day)?;
            data.setup.friday_upgrade_handled.insert(id);
            changes.created.push(id);
        }
        for (index, deed, hidden) in edits {
            if hidden {
                data.setup.friday_upgrade_handled.insert(deed.id);
            }
            changes.edited.push(deed.id);
            data.deeds[index] = deed;
        }
        Some(())
    }

    fn existing_replacement(&self, data: &OwnerData, key: &str) -> Option<usize> {
        data.deeds
            .iter()
            .enumerate()
            .filter(|(_, deed)| {
                !data.deleted_deeds.contains(&deed.id)
                    && data
                        .setup
                        .starter_keys
                        .get(&deed.id)
                        .is_some_and(|stored| stored == key)
            })
            .min_by_key(|(_, deed)| {
                // An active or scheduled copy takes precedence over a restore.
                (
                    !self.due_today(data, deed),
                    !deed.is_active_on_or_after(self.today),
                    !friday_editable(data, deed.id),
                )
            })
            .map(|(index, _)| index)
    }

    fn pair_start(
        &self,
        data: &OwnerData,
        sources: &[(usize, &Deed, &str)],
        replacement: Option<usize>,
    ) -> WerdyDay {
        if self.today.weekday() != Weekday::Friday {
            return self.today;
        }
        let Some(selection) = &self.selection else {
            return self.start_day(true);
        };
        let source_marked = sources
            .iter()
            .any(|(_, deed, _)| data.marks.contains_key(&(deed.id, self.today)));
        let replacement = replacement.map(|index| &data.deeds[index]);
        let source_open = sources.iter().any(|(_, deed, _)| {
            !selection.activated.contains(&deed.id) && self.due_today(data, deed)
        });
        let replacement_starts_later = replacement.is_some_and(|deed| {
            deed.is_active_on_or_after(self.today) && !self.due_today(data, deed)
        });
        self.start_day(source_marked || source_open || replacement_starts_later)
    }

    fn due_today(&self, data: &OwnerData, deed: &Deed) -> bool {
        deed.is_due_on(self.today, &data.settings.calendar, &data.marks)
    }

    fn start_day(&self, keep_open_friday: bool) -> WerdyDay {
        // A tab opened before the upgrade can still record Dhuhr on this Friday.
        if self.today.weekday() == Weekday::Friday && keep_open_friday {
            self.today.next().unwrap_or(self.today)
        } else {
            self.today
        }
    }

    fn edit_unpaired_deeds(&self, data: &mut OwnerData, changes: &mut FridayChanges) {
        let day = self.start_day(self.selection.is_none());
        for index in 0..data.deeds.len() {
            let deed = &data.deeds[index];
            let Some(key) = data.setup.starter_keys.get(&deed.id) else {
                continue;
            };
            if self.held_keys.contains(key)
                || self
                    .catalog
                    .friday
                    .adds
                    .iter()
                    .any(|entry| entry.for_deeds.contains(key))
                || self
                    .selection
                    .as_ref()
                    .is_some_and(|selection| !selection.activated.contains(&deed.id))
            {
                continue;
            }
            if let Some((revised, hidden)) = self.edit_source(data, deed, key, day) {
                if hidden {
                    data.setup.friday_upgrade_handled.insert(deed.id);
                }
                changes.edited.push(deed.id);
                data.deeds[index] = revised;
            }
        }
    }

    fn edit_source(
        &self,
        data: &OwnerData,
        deed: &Deed,
        key: &str,
        day: WerdyDay,
    ) -> Option<(Deed, bool)> {
        if !friday_editable(data, deed.id)
            || (self.selection.is_none() && deed.is_archived_on(self.today))
        {
            return None;
        }
        let current = deed.rule_on(day)?;
        let handled = data.setup.friday_upgrade_handled.contains(&deed.id);
        if !handled
            && let Some((rule, hidden)) = friday_rule(
                current,
                self.catalog,
                key,
                deed.rule_versions().map(|(_, rule)| rule),
            )
        {
            let mut revised = deed.clone();
            if revised.change_rule(day, rule).is_ok() {
                return Some((revised, hidden));
            }
        }
        if day.weekday() != Weekday::Friday
            || day != self.today
            || (handled && self.selection.is_none())
        {
            return None;
        }
        // Bring Saturday's existing rule forward when the pair switches today.
        let history = deed
            .rule_versions()
            .filter_map(|(from, rule)| (from <= day).then_some(rule));
        let (rule, hidden) = friday_rule(current, self.catalog, key, history)?;
        Some((copy_friday_rule_into_today(deed, day, &rule)?, hidden))
    }
}

fn friday_editable(data: &OwnerData, id: DeedId) -> bool {
    !data.deleted_deeds.contains(&id)
        && !data.sync.cohort_locked_deeds.contains(&id)
        && !data.sync.added_by.contains_key(&id)
        && !data
            .sync
            .deed_keys
            .get(&id)
            .is_some_and(|key| key.install.starts_with(WATCHER_INSTALL_PREFIX))
}

fn source_can_count_on_friday(deed: &Deed, start: WerdyDay) -> bool {
    // A retained owner rule can start later, or take effect again after an archive ends.
    std::iter::once(start)
        .chain(deed.rule_versions().map(|(day, _)| day))
        .chain(deed.past_archives().iter().map(|&(_, end)| end))
        .filter(|&day| day >= start)
        .filter_map(friday_on_or_after)
        .any(|friday| {
            !deed.is_archived_on(friday)
                && deed
                    .rule_on(friday)
                    .is_some_and(|rule| !excludes_friday(&rule.schedule))
        })
}

fn friday_on_or_after(mut day: WerdyDay) -> Option<WerdyDay> {
    while day.weekday() != Weekday::Friday {
        day = day.next().ok()?;
    }
    Some(day)
}

fn copy_friday_rule_into_today(
    deed: &Deed,
    today: WerdyDay,
    tomorrow_rule: &DeedRule,
) -> Option<Deed> {
    let tomorrow = today.next().ok()?;
    if !deed
        .rule_versions()
        .any(|(day, rule)| day == tomorrow && rule == tomorrow_rule)
    {
        return None;
    }
    deed.with_rule_edits([(today, tomorrow_rule.clone())])
}

fn skip_open_friday(deed: &Deed, friday: WerdyDay, saturday: WerdyDay) -> Option<Deed> {
    let mut friday_rule = deed.rule_on(friday)?.clone();
    let saturday_rule = deed.rule_on(saturday)?.clone();
    // Saturday's rule ends this exclusion before the temporary schedule can be due.
    friday_rule.schedule = Schedule::Weekdays([Weekday::Saturday].into());
    deed.with_rule_edits([(friday, friday_rule), (saturday, saturday_rule)])
}

fn friday_rule<'a>(
    current: &DeedRule,
    catalog: &Catalog,
    key: &str,
    history: impl Iterator<Item = &'a DeedRule>,
) -> Option<(DeedRule, bool)> {
    let (was_hidden, was_grouped) = history.fold((false, false), |(hidden, grouped), rule| {
        (
            hidden || excludes_friday(&rule.schedule),
            grouped || rule.slot.0 == JUMUAH_GROUP,
        )
    });
    let mut rule = current.clone();
    let hidden_schedule = if !was_hidden && catalog.friday.hidden.iter().any(|hidden| hidden == key)
    {
        rule.schedule.without_weekday(Weekday::Friday)
    } else {
        None
    };
    let hidden = hidden_schedule.is_some();
    if let Some(schedule) = hidden_schedule {
        rule.schedule = schedule;
    }
    let move_group = !was_grouped && catalog.group_of(key) == Some(JUMUAH_GROUP);
    if move_group {
        rule.slot = SlotKey::new(JUMUAH_GROUP);
    }
    (hidden || move_group).then_some((rule, hidden))
}

/// Copies eligible Friday marks along the catalog's mark pairs after a merge.
pub(crate) fn copy_hidden_friday_marks(
    records: &mut OwnerData,
    catalog: &Catalog,
    held_deed_ids: &BTreeSet<DeedId>,
    changed_at: u64,
) {
    let held_keys: BTreeSet<_> = held_deed_ids
        .iter()
        .filter_map(|id| records.setup.starter_keys.get(id))
        .collect();
    let held_replacements: BTreeSet<_> = catalog
        .friday
        .adds
        .iter()
        .filter(|addition| {
            held_keys.contains(&addition.deed)
                || addition.for_deeds.iter().any(|key| held_keys.contains(key))
        })
        .map(|addition| &addition.deed)
        .collect();
    let mut copies = BTreeMap::new();
    for pair in &catalog.friday.mark_pairs {
        if held_replacements.contains(&pair.to) {
            continue;
        }
        let congregation = is_binary_congregation(catalog, &pair.to);
        for (destination, entry) in friday_mark_copies(records, pair, congregation) {
            copies.entry(destination).or_insert(entry);
        }
    }
    for ((id, day), entry) in copies {
        records.set_mark(id, day, Some(entry), changed_at);
    }
}

fn friday_mark_copies<'a>(
    records: &'a OwnerData,
    pair: &'a werdy_data::FridayMarkPair,
    congregation: bool,
) -> impl Iterator<Item = ((DeedId, WerdyDay), MarkEntry)> + 'a {
    editable_starter_deeds(records, &pair.from)
        .flat_map(move |source| hidden_friday_marks(records, source, congregation))
        .filter_map(move |(day, entry)| {
            let replacement = editable_starter_deeds(records, &pair.to)
                .find(|deed| deed.is_due_on(day, &records.settings.calendar, &records.marks))?;
            let key = (replacement.id, day);
            (!records.marks.contains_key(&key) && !records.cleared_marks.contains_key(&key))
                .then_some((key, entry))
        })
}

fn editable_starter_deeds<'a>(
    records: &'a OwnerData,
    key: &'a str,
) -> impl Iterator<Item = &'a Deed> + 'a {
    records.deeds.iter().filter(move |deed| {
        friday_editable(records, deed.id)
            && records
                .setup
                .starter_keys
                .get(&deed.id)
                .is_some_and(|saved| saved == key)
    })
}

fn hidden_friday_marks(
    records: &OwnerData,
    source: &Deed,
    congregation: bool,
) -> Vec<(WerdyDay, MarkEntry)> {
    let Some(switched_on) = friday_switch_day(records, source) else {
        return Vec::new();
    };
    records
        .marks
        .range((source.id, switched_on)..)
        .take_while(|((id, _), _)| *id == source.id)
        .filter_map(|(&(_, day), entry)| {
            if day.weekday() != Weekday::Friday
                || source.is_archived_on(day)
                || !source
                    .rule_on(day)
                    .is_some_and(|rule| excludes_friday(&rule.schedule))
            {
                return None;
            }
            let mark = match entry.mark {
                Mark::Done | Mark::Missed => entry.mark,
                Mark::Partial(_) if congregation => Mark::Done,
                Mark::Partial(_) | Mark::Count(_) => return None,
            };
            Some((day, MarkEntry::new(mark, entry.entered_on)))
        })
        .collect()
}

fn friday_switch_day(records: &OwnerData, source: &Deed) -> Option<WerdyDay> {
    if records.setup.friday_upgrade_handled.contains(&source.id) {
        // A change on the day the source was added replaces its first rule in place.
        return source
            .rule_versions()
            .find_map(|(day, rule)| excludes_friday(&rule.schedule).then_some(day));
    }
    source
        .rule_versions()
        .zip(source.rule_versions().skip(1))
        .find_map(|((_, before), (day, after))| {
            (before.schedule.without_weekday(Weekday::Friday).as_ref() == Some(&after.schedule))
                .then_some(day)
        })
}

pub(crate) fn excludes_friday(schedule: &Schedule) -> bool {
    matches!(schedule, Schedule::Weekdays(days) if !days.contains(&Weekday::Friday))
}
