//! Pure catalog conversion and set selection.

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{
    CategoryKey, Deed, DeedId, DeedRule, Mark, MarkEntry, PrayerSource, Schedule, SlotKey, Target,
    Weekday, Weight, WerdyDay,
};
use werdy_data::{Catalog, Deed as CatalogDeed, Schedule as CatalogSchedule};
use werdy_store::{DeedName, OwnerData, WATCHER_INSTALL_PREFIX};

const JUMUAH_GROUP: &str = "jumuah";

/// Recognise prayer deeds from saved sheets made before set identities existed.
pub fn migrate_legacy_prayers(data: &mut OwnerData) -> bool {
    let Ok(catalog) = crate::editor_data::catalog() else {
        return false;
    };
    let mut prayer_keys = catalog.fard_prayers.iter().map(|prayer| &prayer.on_time);
    let mut changed = false;
    for deed in &data.deeds {
        if data.starter_keys.contains_key(&deed.id) {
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
            data.starter_keys.insert(deed.id, key.clone());
            changed = true;
        }
    }
    if changed && prayer_keys.all(|key| data.starter_keys.values().any(|stored| stored == key)) {
        data.chosen_sets.insert("five_prayers".to_owned());
    }
    changed
}

/// Applies catalog catch up defaults to eligible older deeds from today.
pub fn apply_starter_catch_up_defaults(
    records: &mut OwnerData,
    catalog: &Catalog,
    today: WerdyDay,
) -> Result<(), werdy_core::Error> {
    // An empty sheet can still receive older starters on first sync.
    if records.catch_up_defaults_applied || records.deeds.is_empty() {
        return Ok(());
    }
    let mut edits = Vec::new();
    for deed in records.deeds_with_owner_rules() {
        let default_is_off = records
            .starter_keys
            .get(&deed.id)
            .and_then(|key| catalog.deed(key))
            .is_some_and(|starter| !starter.catch_up);
        if !default_is_off
            || records.cohort_locked_deeds.contains(&deed.id)
            || deed.is_archived_on(today)
        {
            continue;
        }
        if let Some(rule) = deed.rule_on(today).filter(|rule| rule.catch_up) {
            let mut rule = rule.clone();
            rule.catch_up = false;
            let mut owner = deed.clone();
            owner.change_rule_until_next_version(today, rule)?;
            edits.push(owner);
        }
    }
    for deed in edits {
        records.replace_owner_deed(deed);
    }
    records.catch_up_defaults_applied = true;
    Ok(())
}

#[cfg(test)]
pub fn five_prayers(today: werdy_core::WerdyDay) -> Result<OwnerData, werdy_data::Error> {
    let catalog = werdy_data::builtin()?;
    let mut data = OwnerData::default();
    if let Some(set) = catalog.set("five_prayers") {
        for key in &set.deeds {
            if let Some(deed) = catalog
                .deed(key)
                .and_then(|deed| rule(deed).map(|rule| (deed, rule)))
            {
                let id = data.next_deed_id();
                data.last_deed_id = id.0;
                data.deeds.push(werdy_core::Deed::new(id, today, deed.1));
                data.names
                    .insert(id, werdy_store::DeedName::Key(deed.0.name.clone()));
                data.starter_keys.insert(id, key.clone());
            }
        }
    }
    data.first_run_complete = true;
    data.chosen_sets.insert("five_prayers".to_owned());
    Ok(data)
}

/// Where the owner marks each fard prayer, in day order (decision 0049). The
/// congregation deeds come from a level or the mosque prayer set and the on
/// time deed from the five prayers set. A prayer the owner has no deed for is
/// left out.
pub fn fard_prayer_sources(data: &OwnerData) -> Vec<PrayerSource> {
    let Ok(catalog) = crate::editor_data::catalog() else {
        return Vec::new();
    };
    prayer_sources_from_catalog(data, catalog)
}

fn prayer_sources_from_catalog(data: &OwnerData, catalog: &Catalog) -> Vec<PrayerSource> {
    let id_of = |key: &str| {
        data.starter_keys
            .iter()
            .find(|(_, stored)| *stored == key)
            .map(|(id, _)| *id)
    };
    catalog
        .fard_prayers
        .iter()
        .map(|prayer| PrayerSource {
            prayer: SlotKey::new(&prayer.slot),
            on_time: id_of(&prayer.on_time),
            congregation: prayer
                .congregation
                .iter()
                .filter_map(|key| id_of(key))
                .collect(),
            binary_congregation: prayer.binary_congregation.as_deref().and_then(id_of),
        })
        .filter(|source| source.on_time.is_some() || !source.congregation.is_empty())
        .collect()
}

/// Whether this starter deed takes only done and missed congregation marks.
pub fn is_binary_congregation(catalog: &Catalog, key: &str) -> bool {
    catalog
        .fard_prayers
        .iter()
        .any(|prayer| prayer.binary_congregation.as_deref() == Some(key))
}

/// The sunnah deeds this sheet has, grouped by prayer, in day order (decision
/// 0053). A prayer with none of them is left out.
pub fn sunnah_sources(data: &OwnerData) -> Vec<werdy_core::SunnahSource> {
    let Ok(catalog) = crate::editor_data::catalog() else {
        return Vec::new();
    };
    catalog
        .sunnah_prayers
        .iter()
        .map(|prayer| werdy_core::SunnahSource {
            prayer: SlotKey::new(&prayer.slot),
            deeds: prayer
                .deeds
                .iter()
                .filter_map(|key| {
                    data.starter_keys
                        .iter()
                        .find(|(_, stored)| *stored == key)
                        .map(|(id, _)| *id)
                })
                .collect(),
        })
        .filter(|source| !source.deeds.is_empty())
        .collect()
}

/// Resolve the habit table against the starter keys already saved with this sheet.
pub fn habit_sources(data: &OwnerData) -> Vec<werdy_core::HabitSource> {
    let Ok(catalog) = crate::editor_data::catalog() else {
        return Vec::new();
    };
    catalog
        .habits
        .iter()
        .filter_map(|habit| {
            let prayers: Vec<_> = habit
                .prayers
                .iter()
                .filter_map(|prayer| {
                    let deeds: Vec<_> = data
                        .starter_keys
                        .iter()
                        .filter(|(_, key)| prayer.deeds.contains(key))
                        .map(|(id, _)| *id)
                        .collect();
                    (!deeds.is_empty()).then(|| werdy_core::HabitPrayer {
                        prayer: SlotKey::new(&prayer.slot),
                        deeds,
                    })
                })
                .collect();
            (!prayers.is_empty()).then(|| werdy_core::HabitSource {
                key: habit.key.clone(),
                prayers,
            })
        })
        .collect()
}

/// The other sunnah prayers this sheet has, such as witr, in data order. Each
/// comes with the text key of its name. One with none of its deeds is left
/// out. They do not count in the sunnah score.
pub fn sunnah_other_sources(data: &OwnerData) -> Vec<(String, werdy_core::SunnahSource)> {
    let Ok(catalog) = crate::editor_data::catalog() else {
        return Vec::new();
    };
    catalog
        .sunnah_others
        .iter()
        .filter_map(|other| {
            let name = catalog.deed(other.deeds.first()?)?.name.clone();
            let deeds: Vec<_> = other
                .deeds
                .iter()
                .filter_map(|key| {
                    data.starter_keys
                        .iter()
                        .find(|(_, stored)| *stored == key)
                        .map(|(id, _)| *id)
                })
                .collect();
            (!deeds.is_empty()).then(|| {
                (
                    name,
                    werdy_core::SunnahSource {
                        prayer: SlotKey::new(&other.key),
                        deeds,
                    },
                )
            })
        })
        .collect()
}

/// Places in sheet order: time slots, then groups, then any time (0045).
/// A deed's place is stored in its rule's slot key.
pub fn slot_order() -> Vec<SlotKey> {
    crate::editor_data::catalog().map_or_else(
        |_| Vec::new(),
        |catalog| {
            catalog
                .sheet_order
                .iter()
                .map(|key| SlotKey::new(key))
                .collect()
        },
    )
}

/// Fluent key that names a place: `group-<key>` for a group, else `slot-<key>`.
pub fn place_name_key(place: &str) -> String {
    let group = crate::editor_data::catalog()
        .is_ok_and(|catalog| catalog.groups.iter().any(|key| key == place));
    if group {
        format!("group-{place}")
    } else {
        format!("slot-{place}")
    }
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
        .filter_map(|id| data.starter_keys.get(id))
        .collect();
    let mut edits = Vec::new();
    for deed in data.deeds_with_owner_rules() {
        if held_deed_ids.contains(&deed.id) || data.level_group_move_handled.contains(&deed.id) {
            continue;
        }
        let Some(group) = data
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
        let mut owner = deed.clone();
        if owner.change_rule(today, rule).is_ok() {
            edits.push(owner);
        }
    }
    let moved = edits.iter().map(|deed| deed.id).collect();
    for deed in edits {
        data.level_group_move_handled.insert(deed.id);
        data.replace_owner_deed(deed);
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
        .filter_map(|id| data.starter_keys.get(id).cloned())
        .collect();
    let changes = apply_friday_rules(data, catalog, today, &held_keys, None).unwrap_or_default();
    if !data.first_run_complete {
        data.first_run.setup_deed_ids.extend(&changes.created);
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
            .deeds_with_owner_rules()
            .filter_map(|deed| {
                let key = data.starter_keys.get(&deed.id)?;
                (!data.deleted_deeds.contains(&deed.id) && entry.for_deeds.contains(key))
                    .then_some((deed, key.as_str()))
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
        for (deed, key) in sources {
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
                edits.push((deed, hidden));
            }
        }

        if let Some(index) = replacement {
            let deed = data.owner_deed(data.deeds[index].id)?;
            if self.selection.is_some() && !deed.is_active_on_or_after(self.today) {
                if source_keeps_friday
                    || !deed.is_archived_on(self.today)
                    || !friday_editable(data, deed.id)
                {
                    return Some(());
                }
                let mut restored = deed.clone();
                restored.restore(day).ok()?;
                edits.push((restored, false));
            } else if !marked_replacement_due
                && self.today.weekday() == Weekday::Friday
                && source_due_today
                && self.due_today(data, deed)
            {
                if day != self.today && !source_keeps_friday && friday_editable(data, deed.id) {
                    let mut next_rule = deed.rule_on(day)?.clone();
                    self.apply_pending_catch_up_default(data, deed, day, &mut next_rule);
                    edits.push((skip_open_friday(deed, self.today, day, next_rule)?, false));
                } else if restored_source_due_today {
                    return None;
                }
            }
        } else if self.selection.is_some() || hid_source {
            if source_keeps_friday {
                return Some(());
            }
            let id = add_starter_deed(data, self.catalog, &entry.deed, day)?;
            data.friday_upgrade_handled.insert(id);
            changes.created.push(id);
        }
        for (deed, hidden) in edits {
            if hidden {
                data.friday_upgrade_handled.insert(deed.id);
            }
            changes.edited.push(deed.id);
            data.replace_owner_deed(deed);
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
        sources: &[(&Deed, &str)],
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
            .any(|(deed, _)| data.marks.contains_key(&(deed.id, self.today)));
        let replacement = replacement.map(|index| &data.deeds[index]);
        let source_open = sources
            .iter()
            .any(|(deed, _)| !selection.activated.contains(&deed.id) && self.due_today(data, deed));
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
            let Some(deed) = data.owner_deed(data.deeds[index].id) else {
                continue;
            };
            let Some(key) = data.starter_keys.get(&deed.id) else {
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
                    data.friday_upgrade_handled.insert(revised.id);
                }
                changes.edited.push(revised.id);
                data.replace_owner_deed(revised);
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
        let handled = data.friday_upgrade_handled.contains(&deed.id);
        if !handled
            && let Some((mut rule, hidden)) = friday_rule(
                current,
                self.catalog,
                key,
                deed.rule_versions().map(|(_, rule)| rule),
            )
        {
            let mut revised = deed.clone();
            self.apply_pending_catch_up_default(data, deed, day, &mut rule);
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

    fn apply_pending_catch_up_default(
        &self,
        data: &OwnerData,
        deed: &Deed,
        day: WerdyDay,
        rule: &mut DeedRule,
    ) {
        // Carry today's default into a new Saturday version and keep queued owner choices.
        if day > self.today
            && !data.catch_up_defaults_applied
            && !deed.rule_versions().any(|(from, _)| from == day)
            && data
                .starter_keys
                .get(&deed.id)
                .and_then(|key| self.catalog.deed(key))
                .is_some_and(|starter| !starter.catch_up)
        {
            rule.catch_up = false;
        }
    }
}

fn friday_editable(data: &OwnerData, id: DeedId) -> bool {
    !data.deleted_deeds.contains(&id)
        && !data.cohort_locked_deeds.contains(&id)
        && !data.added_by.contains_key(&id)
        && !data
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

fn skip_open_friday(
    deed: &Deed,
    friday: WerdyDay,
    saturday: WerdyDay,
    saturday_rule: DeedRule,
) -> Option<Deed> {
    let mut friday_rule = deed.rule_on(friday)?.clone();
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

/// Allocates a deed and records its catalog name and starter identity.
pub(crate) fn add_starter_deed(
    data: &mut OwnerData,
    catalog: &Catalog,
    key: &str,
    start: WerdyDay,
) -> Option<DeedId> {
    let starter = catalog.deed(key)?;
    let rule = rule(starter)?;
    let id = data.next_deed_id();
    if id.0 <= data.last_deed_id {
        return None;
    }
    data.last_deed_id = id.0;
    data.deeds.push(Deed::new(id, start, rule));
    data.names.insert(id, DeedName::Key(starter.name.clone()));
    if catalog.group_of(key).is_some() {
        data.level_group_move_handled.insert(id);
    }
    data.starter_keys.insert(id, key.to_owned());
    Some(id)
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
        .filter_map(|id| records.starter_keys.get(id))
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
    if records.friday_upgrade_handled.contains(&source.id) {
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

fn excludes_friday(schedule: &Schedule) -> bool {
    matches!(schedule, Schedule::Weekdays(days) if !days.contains(&Weekday::Friday))
}

/// Keys a set would add to this sheet. Shared deeds appear once.
pub fn missing_deeds(
    catalog: &Catalog,
    data: &OwnerData,
    selected: &BTreeSet<String>,
) -> Vec<String> {
    let mut seen: BTreeSet<_> = data.starter_keys.values().cloned().collect();
    catalog
        .sets
        .iter()
        .filter(|set| selected.contains(&set.key))
        .flat_map(|set| &set.deeds)
        .filter(|key| seen.insert((*key).clone()))
        .cloned()
        .collect()
}

pub fn selected_deeds(catalog: &Catalog, selected: &BTreeSet<String>) -> BTreeSet<String> {
    selected
        .iter()
        .filter_map(|key| catalog.set(key))
        .flat_map(|set| set.deeds.iter().cloned())
        .collect()
}

pub fn rule(deed: &CatalogDeed) -> Option<DeedRule> {
    let schedule = match &deed.schedule {
        CatalogSchedule::EveryDay => Schedule::EveryDay,
        CatalogSchedule::Weekdays(days) => Schedule::Weekdays(
            days.iter()
                .map(|day| match day {
                    werdy_data::Weekday::Monday => Weekday::Monday,
                    werdy_data::Weekday::Tuesday => Weekday::Tuesday,
                    werdy_data::Weekday::Wednesday => Weekday::Wednesday,
                    werdy_data::Weekday::Thursday => Weekday::Thursday,
                    werdy_data::Weekday::Friday => Weekday::Friday,
                    werdy_data::Weekday::Saturday => Weekday::Saturday,
                    werdy_data::Weekday::Sunday => Weekday::Sunday,
                })
                .collect(),
        ),
        CatalogSchedule::Hijri(key) => Schedule::Hijri(
            crate::editor_data::ranges()
                .ok()?
                .into_iter()
                .find(|range| range.key == *key)?
                .range()
                .ok()?,
        ),
        CatalogSchedule::OnceAWeek => Schedule::OnceAWeek,
        CatalogSchedule::WhenItComesUp => Schedule::WhenItComesUp,
    };
    let target = deed
        .target
        .as_ref()
        .map(|target| Target::new(target.amount, &target.unit))
        .transpose()
        .ok()?;
    Some(DeedRule {
        schedule,
        target,
        category: CategoryKey::new(&deed.category),
        slot: SlotKey::new(deed.place()),
        weight: Weight::DEFAULT,
        catch_up: deed.catch_up,
    })
}

#[cfg(test)]
mod tests {
    use super::{fard_prayer_sources, missing_deeds, place_name_key, rule, slot_order};
    use std::collections::BTreeSet;
    use werdy_core::DeedId;
    use werdy_store::OwnerData;

    fn sources_of(keys: &[(u64, &str)]) -> Vec<(String, Option<u64>, Vec<u64>)> {
        let mut data = OwnerData::default();
        for (id, key) in keys {
            data.starter_keys.insert(DeedId(*id), (*key).to_owned());
        }
        fard_prayer_sources(&data)
            .into_iter()
            .map(|source| {
                (
                    source.prayer.0,
                    source.on_time.map(|id| id.0),
                    source.congregation.iter().map(|id| id.0).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn saved_starter_set_resolves_rawatib_in_prayer_order() -> Result<(), Box<dyn std::error::Error>>
    {
        let today = werdy_core::WerdyDay::new(2026, 12, 9)?;
        let mut app =
            crate::state::AppState::start(&werdy_store::MemoryStore::default(), today, Vec::new());
        app.toggle_set("sunnah_prayers")
            .map_err(|_| "could not select sunnah prayers")?;
        let habits = super::habit_sources(&app.data);
        let [rawatib] = habits.as_slice() else {
            return Err("expected rawatib alone".into());
        };
        assert_eq!(rawatib.key, "rawatib");
        let prayers: Vec<_> = rawatib
            .prayers
            .iter()
            .map(|prayer| {
                let keys: Vec<_> = prayer
                    .deeds
                    .iter()
                    .map(|id| app.data.starter_keys[id].as_str())
                    .collect();
                (prayer.prayer.0.as_str(), keys)
            })
            .collect();
        assert_eq!(
            prayers,
            [
                ("fajr", vec!["sunnah_before_fajr"]),
                (
                    "dhuhr",
                    vec![
                        "sunnah_before_dhuhr",
                        "sunnah_after_dhuhr",
                        "sunnah_after_jumuah"
                    ]
                ),
                ("maghrib", vec!["sunnah_after_maghrib"]),
                ("isha", vec!["sunnah_after_isha"]),
            ]
        );
        Ok(())
    }

    #[test]
    fn custom_deed_in_a_prayer_slot_has_no_habit() -> Result<(), Box<dyn std::error::Error>> {
        let today = werdy_core::WerdyDay::new(2026, 12, 9)?;
        let catalog = werdy_data::builtin()?;
        let rule = rule(
            catalog
                .deed("fajr_opening_takbir")
                .ok_or("missing takbir")?,
        )
        .ok_or("missing rule")?;
        let mut data = OwnerData::default();
        data.deeds
            .push(werdy_core::Deed::new(DeedId(1), today, rule));
        assert!(super::habit_sources(&data).is_empty());
        Ok(())
    }

    #[test]
    fn fard_prayers_follow_day_order_and_skip_prayers_with_no_deed() {
        let found = sources_of(&[
            (7, "isha_on_time"),
            (3, "sunnah_before_fajr"),
            (5, "fajr_on_time"),
            (9, "asr_on_time"),
        ]);
        assert_eq!(
            found,
            [
                ("fajr".into(), Some(5), vec![]),
                ("asr".into(), Some(9), vec![]),
                ("isha".into(), Some(7), vec![]),
            ]
        );
    }

    #[test]
    fn a_level_owner_gets_all_five_prayers_from_congregation_deeds() {
        let found = sources_of(&[
            (1, "lv_fajr_congregation"),
            (2, "lv_dhuhr_congregation"),
            (3, "lv_asr_congregation"),
            (4, "lv_maghrib_congregation"),
            (5, "lv_isha_congregation"),
            (6, "asr_on_time"),
            (7, "asr_congregation"),
        ]);
        let slots: Vec<_> = found.iter().map(|(slot, _, _)| slot.as_str()).collect();
        assert_eq!(slots, ["fajr", "dhuhr", "asr", "maghrib", "isha"]);
        assert_eq!(found[0], ("fajr".into(), None, vec![1]));
        assert_eq!(found[2], ("asr".into(), Some(6), vec![3, 7]));
    }

    #[test]
    fn a_sheet_without_prayer_deeds_has_no_fard_prayers() {
        assert!(sources_of(&[(3, "sunnah_before_fajr")]).is_empty());
    }

    #[test]
    fn jumuah_uses_the_dhuhr_congregation_source_with_binary_marks() {
        let mut data = OwnerData::default();
        let id = DeedId(1);
        data.starter_keys.insert(id, "jumuah_prayer".into());

        let sources = fard_prayer_sources(&data);

        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].prayer.0, "dhuhr");
        assert_eq!(sources[0].congregation, [id]);
        assert_eq!(sources[0].binary_congregation, Some(id));
    }

    #[test]
    fn the_sheet_and_report_follow_the_catalog_binary_key() -> Result<(), werdy_data::Error> {
        let mut catalog = werdy_data::builtin()?;
        let mut data = OwnerData::default();
        data.starter_keys.insert(DeedId(1), "jumuah_prayer".into());
        data.starter_keys
            .insert(DeedId(2), "dhuhr_congregation".into());
        catalog.fard_prayers.retain(|prayer| prayer.slot == "dhuhr");
        for (key, id) in [(Some("dhuhr_congregation"), Some(DeedId(2))), (None, None)] {
            catalog.fard_prayers[0].binary_congregation = key.map(str::to_owned);
            let sources = super::prayer_sources_from_catalog(&data, &catalog);
            assert_eq!(sources[0].binary_congregation, id);
            assert_eq!(
                super::is_binary_congregation(&catalog, "dhuhr_congregation"),
                key.is_some()
            );
            assert!(!super::is_binary_congregation(&catalog, "jumuah_prayer"));
        }
        Ok(())
    }

    #[test]
    fn overlapping_sets_add_shared_deed_once() -> Result<(), Box<dyn std::error::Error>> {
        let catalog = werdy_data::builtin()?;
        let a = catalog
            .sets
            .iter()
            .find(|a| {
                catalog
                    .sets
                    .iter()
                    .any(|b| a.key != b.key && a.deeds.iter().any(|key| b.deeds.contains(key)))
            })
            .ok_or("no overlap")?;
        let b = catalog
            .sets
            .iter()
            .find(|b| a.key != b.key && a.deeds.iter().any(|key| b.deeds.contains(key)))
            .ok_or("no second set")?;
        let selected = BTreeSet::from([a.key.clone(), b.key.clone()]);
        let keys = missing_deeds(&catalog, &OwnerData::default(), &selected);
        assert_eq!(keys.len(), keys.iter().collect::<BTreeSet<_>>().len());
        assert!(keys.len() < a.deeds.len() + b.deeds.len());
        assert_eq!(keys.first(), a.deeds.first());
        Ok(())
    }

    #[test]
    fn every_catalog_deed_has_a_core_rule() -> Result<(), Box<dyn std::error::Error>> {
        let catalog = werdy_data::builtin()?;
        assert!(catalog.deeds.iter().all(|deed| rule(deed).is_some()));
        Ok(())
    }

    #[test]
    fn a_group_is_named_by_a_group_key_and_a_slot_by_a_slot_key() {
        assert_eq!(place_name_key("quran"), "group-quran");
        assert_eq!(place_name_key("self_review"), "group-self_review");
        assert_eq!(place_name_key("fajr"), "slot-fajr");
        assert_eq!(place_name_key("any_time"), "slot-any_time");
    }

    #[test]
    fn the_sheet_order_puts_groups_between_night_and_any_time() {
        let order: Vec<_> = slot_order().into_iter().map(|key| key.0).collect();
        let night = order.iter().position(|key| key == "night");
        let quran = order.iter().position(|key| key == "quran");
        let any_time = order.iter().position(|key| key == "any_time");
        assert!(night < quran && quran < any_time, "{order:?}");
        assert_eq!(order.last().map(String::as_str), Some("any_time"));
    }

    #[test]
    fn a_level_deed_keeps_its_group_as_its_place() -> Result<(), Box<dyn std::error::Error>> {
        let catalog = werdy_data::builtin()?;
        let parents = catalog.deed("lv_parents").ok_or("missing deed")?;
        let rule = rule(parents).ok_or("no rule")?;
        assert_eq!(rule.slot.0, "heart_and_character");
        Ok(())
    }

    mod friday {
        use super::super::{
            apply_friday_jumuah, migrate_legacy_prayers, move_level_deeds_to_groups,
        };
        use std::collections::BTreeSet;
        use werdy_core::{
            CategoryKey, Deed, DeedId, DeedRule, Schedule, SlotKey, Weekday, Weight, WerdyDay,
        };
        use werdy_store::{DeedKey, DeedName, OwnerData, WATCHER_INSTALL_PREFIX};

        type TestResult = Result<(), Box<dyn std::error::Error>>;

        fn add(
            data: &mut OwnerData,
            key: Option<&str>,
            start: WerdyDay,
            schedule: Schedule,
            slot: &str,
        ) -> DeedId {
            let id = data.next_deed_id();
            data.last_deed_id = id.0;
            data.deeds.push(Deed::new(
                id,
                start,
                DeedRule {
                    schedule,
                    target: None,
                    category: CategoryKey::new("prayer"),
                    slot: SlotKey::new(slot),
                    weight: Weight::DEFAULT,
                    catch_up: true,
                },
            ));
            if let Some(key) = key {
                data.starter_keys.insert(id, key.to_owned());
            }
            id
        }

        #[test]
        fn friday_rules_start_saturday_and_create_each_matching_replacement() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 4)?;
            let yesterday = today.previous()?;
            let saturday = today.next()?;
            let last_friday = WerdyDay::new(2026, 11, 27)?;
            let next_friday = WerdyDay::new(2026, 12, 11)?;
            let mut data = OwnerData::default();
            let dhuhr = add(
                &mut data,
                Some("dhuhr_on_time"),
                last_friday,
                Schedule::EveryDay,
                "dhuhr",
            );
            let sunnah = add(
                &mut data,
                Some("sunnah_after_dhuhr"),
                yesterday,
                Schedule::Weekdays(
                    [
                        Weekday::Monday,
                        Weekday::Tuesday,
                        Weekday::Wednesday,
                        Weekday::Thursday,
                        Weekday::Friday,
                    ]
                    .into(),
                ),
                "dhuhr",
            );
            let ghusl = add(
                &mut data,
                Some("friday_ghusl"),
                yesterday,
                Schedule::Weekdays([Weekday::Friday].into()),
                "any_time",
            );
            let past = data.deeds.clone();

            let changes = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());

            assert_eq!(changes.edited, [dhuhr, sunnah, ghusl]);
            assert_eq!(changes.created.len(), 2);
            let due = |day| data.deeds[0].is_due_on(day, &data.settings.calendar, &data.marks);
            assert!(due(last_friday));
            assert!(due(today));
            assert!(due(WerdyDay::new(2026, 12, 10)?));
            assert!(!due(next_friday));
            for (deed, old) in data.deeds.iter().zip(&past) {
                assert_eq!(deed.rule_on(today), old.rule_on(today));
                assert_eq!(
                    deed.rule_versions().last().map(|(day, _)| day),
                    Some(saturday)
                );
            }
            let remaining_days = [
                Weekday::Monday,
                Weekday::Tuesday,
                Weekday::Wednesday,
                Weekday::Thursday,
                Weekday::Saturday,
                Weekday::Sunday,
            ];
            assert_eq!(
                data.deeds[0]
                    .rule_on(saturday)
                    .ok_or("missing Dhuhr rule")?
                    .schedule,
                Schedule::Weekdays(remaining_days.into()),
            );
            assert_eq!(
                data.deeds[1]
                    .rule_on(saturday)
                    .ok_or("missing sunnah rule")?
                    .schedule,
                Schedule::Weekdays(
                    [
                        Weekday::Monday,
                        Weekday::Tuesday,
                        Weekday::Wednesday,
                        Weekday::Thursday
                    ]
                    .into()
                ),
            );
            let old_ghusl = past[2]
                .rule_on(today)
                .ok_or("missing original ghusl rule")?;
            let moved_ghusl = data.deeds[2]
                .rule_on(saturday)
                .ok_or("missing moved ghusl rule")?;
            assert_eq!(moved_ghusl.slot.0, "jumuah");
            assert_eq!(moved_ghusl.schedule, old_ghusl.schedule);
            for key in ["jumuah_prayer", "sunnah_after_jumuah"] {
                let deed = data
                    .deeds
                    .iter()
                    .find(|deed| {
                        data.starter_keys
                            .get(&deed.id)
                            .is_some_and(|stored| stored == key)
                    })
                    .ok_or("missing replacement deed")?;
                let original = catalog.deed(key).ok_or("missing replacement in catalog")?;
                assert!(changes.created.contains(&deed.id));
                assert!(!data.level_group_move_handled.contains(&deed.id));
                assert_eq!(deed.created_on(), saturday);
                assert!(deed.is_due_on(next_friday, &data.settings.calendar, &data.marks));
                assert_eq!(
                    deed.rule_on(saturday).cloned(),
                    super::super::rule(original)
                );
                assert_eq!(
                    deed.rule_on(saturday)
                        .ok_or("missing replacement rule")?
                        .slot
                        .0,
                    "dhuhr"
                );
                assert_eq!(
                    data.names.get(&deed.id),
                    Some(&DeedName::Key(original.name.clone()))
                );
            }
            assert_eq!(
                Some(data.last_deed_id),
                changes.created.last().map(|id| id.0)
            );
            let migrated = data.clone();

            let changes = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());

            assert!(changes.edited.is_empty());
            assert!(changes.created.is_empty());
            assert_eq!(data, migrated);
            Ok(())
        }

        #[test]
        fn marks_on_past_fridays_and_their_due_status_stay_as_they_were() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 9)?;
            let last_friday = WerdyDay::new(2026, 12, 4)?;
            let mut data = OwnerData::default();
            let dhuhr = add(
                &mut data,
                Some("dhuhr_on_time"),
                WerdyDay::new(2026, 11, 20)?,
                Schedule::EveryDay,
                "dhuhr",
            );
            data.marks.insert(
                (dhuhr, last_friday),
                werdy_core::MarkEntry::new(werdy_core::Mark::Done, last_friday),
            );
            let marks = data.marks.clone();
            let due_before = data.deeds[0].is_due_on(last_friday, &data.settings.calendar, &marks);

            let changes = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());

            assert_eq!(changes.edited, [dhuhr]);
            assert_eq!(data.marks, marks);
            assert!(due_before);
            assert!(data.deeds[0].is_due_on(last_friday, &data.settings.calendar, &data.marks));
            Ok(())
        }

        #[test]
        fn each_dhuhr_prayer_habit_gets_its_own_friday_replacement_once() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let friday = WerdyDay::new(2026, 12, 4)?;
            let saturday = friday.next()?;
            for (trigger, replacement) in [
                ("dhuhr_opening_takbir", "jumuah_opening_takbir"),
                ("lv_dhuhr_opening_takbir", "jumuah_opening_takbir"),
                ("dhuhr_dua_before_iqama", "jumuah_dua_between"),
                ("lv_dhuhr_dua_between", "jumuah_dua_between"),
            ] {
                let mut data = OwnerData::default();
                let trigger_id = add(
                    &mut data,
                    Some(trigger),
                    friday.previous()?,
                    Schedule::EveryDay,
                    "dhuhr",
                );

                let changes = apply_friday_jumuah(&mut data, &catalog, friday, &BTreeSet::new());

                assert_eq!(changes.edited, [trigger_id], "{trigger}");
                let [id] = changes.created.as_slice() else {
                    return Err(format!("{trigger} should create only {replacement}").into());
                };
                assert_eq!(
                    data.starter_keys.get(id).map(String::as_str),
                    Some(replacement)
                );
                let deed = data
                    .deeds
                    .iter()
                    .find(|deed| deed.id == *id)
                    .ok_or("missing replacement deed")?;
                assert_eq!(deed.created_on(), saturday);
                let rule = deed.rule_on(saturday).ok_or("missing replacement rule")?;
                assert_eq!(rule.slot.0, "dhuhr");
                assert_eq!(rule.schedule, Schedule::Weekdays([Weekday::Friday].into()));
                let migrated = data.clone();

                let changes = apply_friday_jumuah(&mut data, &catalog, friday, &BTreeSet::new());

                assert!(
                    changes.edited.is_empty() && changes.created.is_empty(),
                    "{trigger}"
                );
                assert_eq!(data, migrated);

                data.deeds.retain(|deed| deed.id != *id);
                data.names.remove(id);
                data.starter_keys.remove(id);
                data.deleted_deeds.insert(*id);
                let after_delete = data.clone();

                let changes = apply_friday_jumuah(&mut data, &catalog, saturday, &BTreeSet::new());

                assert!(
                    changes.edited.is_empty() && changes.created.is_empty(),
                    "{trigger}"
                );
                assert_eq!(data, after_delete);
            }
            Ok(())
        }

        #[test]
        fn a_marked_friday_keeps_its_report_and_all_changes_start_saturday() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let friday = WerdyDay::new(2026, 12, 4)?;
            let saturday = friday.next()?;
            let yesterday = friday.previous()?;
            let mut data = OwnerData::default();
            let dhuhr = add(
                &mut data,
                Some("dhuhr_on_time"),
                yesterday,
                Schedule::EveryDay,
                "dhuhr",
            );
            let sunnah = add(
                &mut data,
                Some("sunnah_after_dhuhr"),
                yesterday,
                Schedule::EveryDay,
                "dhuhr",
            );
            let ghusl = add(
                &mut data,
                Some("friday_ghusl"),
                yesterday,
                Schedule::Weekdays([Weekday::Friday].into()),
                "any_time",
            );
            let mark = werdy_core::MarkEntry::new(werdy_core::Mark::Done, friday);
            data.marks.insert((dhuhr, friday), mark);
            let original = data.deeds.clone();
            let report = |data: &OwnerData| {
                werdy_core::build_report(
                    &data.records(),
                    werdy_core::Period::ThreeDays,
                    0,
                    saturday,
                    werdy_core::ScoreBands::default(),
                )
            };
            let mut expected_report = report(&data)?;

            let changes = apply_friday_jumuah(&mut data, &catalog, friday, &BTreeSet::new());

            expected_report.not_due.extend(&changes.created);
            assert_eq!(report(&data)?, expected_report);
            assert_eq!(data.marks.get(&(dhuhr, friday)), Some(&mark));
            assert_eq!(changes.edited, [dhuhr, sunnah, ghusl]);
            assert_eq!(changes.created.len(), 2);
            for (deed, old) in data.deeds.iter().zip(&original) {
                assert_eq!(deed.rule_on(friday), old.rule_on(friday));
                assert_eq!(
                    deed.rule_versions().last().map(|(day, _)| day),
                    Some(saturday)
                );
            }
            for deed in &data.deeds[original.len()..] {
                assert!(changes.created.contains(&deed.id));
                assert_eq!(deed.created_on(), saturday);
            }
            let migrated = data.clone();
            for day in [friday, saturday] {
                let changes = apply_friday_jumuah(&mut data, &catalog, day, &BTreeSet::new());
                assert!(changes.edited.is_empty());
                assert!(changes.created.is_empty());
                assert_eq!(data, migrated);
            }
            Ok(())
        }

        #[test]
        fn a_marked_thursday_starts_friday_rule_changes_that_day() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let thursday = WerdyDay::new(2026, 12, 3)?;
            let mut data = OwnerData::default();
            let dhuhr = add(
                &mut data,
                Some("dhuhr_on_time"),
                thursday.previous()?,
                Schedule::EveryDay,
                "dhuhr",
            );
            data.marks.insert(
                (dhuhr, thursday),
                werdy_core::MarkEntry::new(werdy_core::Mark::Done, thursday),
            );

            let changes = apply_friday_jumuah(&mut data, &catalog, thursday, &BTreeSet::new());

            assert_eq!(changes.edited, [dhuhr]);
            assert_eq!(changes.created.len(), 1);
            assert_eq!(
                data.deeds[0].rule_versions().last().map(|(day, _)| day),
                Some(thursday)
            );
            assert_eq!(data.deeds[1].created_on(), thursday);
            Ok(())
        }

        #[test]
        fn friday_rules_start_today_if_saturday_is_outside_the_date_range() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let friday = WerdyDay::from_unix_days(i64::from(i32::MAX))?;
            assert_eq!(friday.weekday(), Weekday::Friday);
            let mut data = OwnerData::default();
            let dhuhr = add(
                &mut data,
                Some("dhuhr_on_time"),
                friday.previous()?,
                Schedule::EveryDay,
                "dhuhr",
            );

            let changes = apply_friday_jumuah(&mut data, &catalog, friday, &BTreeSet::new());

            assert_eq!(changes.edited, [dhuhr]);
            assert_eq!(changes.created.len(), 1);
            assert_eq!(
                data.deeds[0].rule_versions().last().map(|(day, _)| day),
                Some(friday)
            );
            assert_eq!(data.deeds[1].created_on(), friday);
            Ok(())
        }

        #[test]
        fn friday_rules_skip_exempt_deeds_and_schedules() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 4)?;
            let yesterday = today.previous()?;
            let mut data = OwnerData::default();
            let mut held = BTreeSet::new();
            for [
                held_key,
                locked_key,
                support_key,
                support_identity_key,
                archived_key,
            ] in [
                [
                    "dhuhr_on_time",
                    "dhuhr_congregation",
                    "dhuhr_first_row",
                    "dhuhr_opening_takbir",
                    "dhuhr_adhkar_after",
                ],
                [
                    "friday_ghusl",
                    "early_to_jumuah",
                    "friday_last_hour_dua",
                    "lv_friday_ghusl",
                    "lv_friday_kahf",
                ],
            ] {
                let mut fresh = |key| {
                    add(
                        &mut data,
                        Some(key),
                        yesterday,
                        Schedule::EveryDay,
                        "any_time",
                    )
                };
                let held_id = fresh(held_key);
                let locked = fresh(locked_key);
                let support = fresh(support_key);
                let support_identity = fresh(support_identity_key);
                let archived = fresh(archived_key);
                held.insert(held_id);
                data.cohort_locked_deeds.insert(locked);
                data.added_by.insert(support, "mentor".to_owned());
                data.deed_keys.insert(
                    support_identity,
                    DeedKey {
                        install: format!("{WATCHER_INSTALL_PREFIX}mentor"),
                        sequence: support_identity.0,
                    },
                );
                data.deeds
                    .iter_mut()
                    .find(|deed| deed.id == archived)
                    .ok_or("missing archived deed")?
                    .archive(today)?;
            }
            for schedule in [
                Schedule::Weekdays([Weekday::Monday].into()),
                Schedule::Weekdays([Weekday::Friday].into()),
                Schedule::OnceAWeek,
                Schedule::WhenItComesUp,
            ] {
                add(
                    &mut data,
                    Some("sunnah_after_dhuhr"),
                    yesterday,
                    schedule,
                    "dhuhr",
                );
            }
            add(
                &mut data,
                Some("lv_dhuhr_makeup"),
                yesterday,
                Schedule::WhenItComesUp,
                "dhuhr",
            );
            add(&mut data, None, yesterday, Schedule::EveryDay, "dhuhr");
            let before = data.clone();

            let changes = apply_friday_jumuah(&mut data, &catalog, today, &held);

            assert!(changes.edited.is_empty());
            assert!(changes.created.is_empty());
            assert_eq!(data, before);
            assert!(
                move_level_deeds_to_groups(&mut data, &catalog, today, &BTreeSet::new()).is_empty()
            );
            assert_eq!(data, before);
            Ok(())
        }

        #[test]
        fn rerun_keeps_deleted_replacement_and_later_owner_overrides() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 4)?;
            let yesterday = today.previous()?;
            let owner_edit_day = today.next()?.next()?;
            let mut data = OwnerData::default();
            add(
                &mut data,
                Some("dhuhr_on_time"),
                yesterday,
                Schedule::EveryDay,
                "dhuhr",
            );
            add(
                &mut data,
                Some("friday_ghusl"),
                yesterday,
                Schedule::EveryDay,
                "any_time",
            );
            let original = data.deeds.clone();
            let changes = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());
            let [replacement] = changes.created.as_slice() else {
                return Err("expected one matching replacement".into());
            };

            data.deeds.retain(|deed| deed.id != *replacement);
            data.starter_keys.remove(replacement);
            data.deleted_deeds.insert(*replacement);
            for (deed, old) in data.deeds.iter_mut().zip(&original) {
                deed.change_rule(
                    owner_edit_day,
                    old.rule_on(yesterday).cloned().ok_or("missing old rule")?,
                )?;
            }
            let owner_edited = data.clone();

            let changes =
                apply_friday_jumuah(&mut data, &catalog, owner_edit_day, &BTreeSet::new());

            assert!(changes.edited.is_empty());
            assert!(changes.created.is_empty());
            assert_eq!(data, owner_edited);
            Ok(())
        }

        #[test]
        fn archived_replacement_blocks_creation_but_not_the_first_source_edit() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 4)?;
            let mut data = OwnerData::default();
            let dhuhr = add(
                &mut data,
                Some("dhuhr_on_time"),
                today,
                Schedule::EveryDay,
                "dhuhr",
            );
            add(
                &mut data,
                Some("jumuah_prayer"),
                today,
                Schedule::Weekdays([Weekday::Friday].into()),
                "dhuhr",
            );
            data.deeds
                .last_mut()
                .ok_or("missing replacement")?
                .archive(today)?;
            let before = data.clone();

            let changes = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());
            assert_eq!(changes.edited, [dhuhr]);
            assert!(changes.created.is_empty());
            assert_eq!(data.deeds.last(), before.deeds.last());
            Ok(())
        }

        #[test]
        fn held_dhuhr_copy_can_fold_yesterdays_edit_before_friday_upgrade() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 4)?;
            let yesterday = today.previous()?;
            let mut data = OwnerData::default();
            let kept = add(
                &mut data,
                Some("dhuhr_on_time"),
                yesterday.previous()?.previous()?,
                Schedule::EveryDay,
                "dhuhr",
            );
            let copy = add(
                &mut data,
                Some("dhuhr_on_time"),
                yesterday.previous()?,
                Schedule::EveryDay,
                "dhuhr",
            );

            let deferred = apply_friday_jumuah(&mut data, &catalog, today, &[copy].into());

            let owner_edit = DeedRule {
                target: Some(werdy_core::Target::new(4, "rakah")?),
                ..data.deeds[1]
                    .rule_on(yesterday)
                    .cloned()
                    .ok_or("missing copy rule")?
            };
            data.deeds[1].change_rule(yesterday, owner_edit.clone())?;
            assert!(data.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
            assert_eq!(data.deeds[0].id, kept);
            assert_eq!(data.deeds[0].rule_on(yesterday), Some(&owner_edit));
            assert!(deferred.edited.is_empty());
            assert!(deferred.created.is_empty());

            let applied = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());
            assert_eq!(applied.edited, [kept]);
            let [replacement] = applied.created.as_slice() else {
                return Err("expected one Jumuah replacement".into());
            };
            assert_eq!(data.starter_keys[replacement], "jumuah_prayer");
            assert_eq!(data.deeds[0].rule_on(yesterday), Some(&owner_edit));
            Ok(())
        }

        #[test]
        fn held_replacement_key_blocks_creation_without_a_live_deed() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 4)?;
            let mut data = OwnerData::default();
            let dhuhr = add(
                &mut data,
                Some("dhuhr_on_time"),
                today,
                Schedule::EveryDay,
                "dhuhr",
            );
            let held = data.next_deed_id();
            data.last_deed_id = held.0;
            data.starter_keys.insert(held, "jumuah_prayer".to_owned());

            let changes = apply_friday_jumuah(&mut data, &catalog, today, &[held].into());

            assert!(changes.edited.is_empty());
            assert!(changes.created.is_empty());

            data.starter_keys.remove(&held);
            let applied = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());
            assert_eq!(applied.edited, [dhuhr]);
            let [replacement] = applied.created.as_slice() else {
                return Err("expected one Jumuah replacement".into());
            };
            assert_eq!(data.starter_keys[replacement], "jumuah_prayer");
            Ok(())
        }

        #[test]
        fn held_dhuhr_source_defers_migration_for_all_sources() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let today = WerdyDay::new(2026, 12, 4)?;
            let mut data = OwnerData::default();
            let held = add(
                &mut data,
                Some("dhuhr_on_time"),
                today,
                Schedule::Weekdays([Weekday::Thursday].into()),
                "dhuhr",
            );
            let other = add(
                &mut data,
                Some("dhuhr_congregation"),
                today,
                Schedule::EveryDay,
                "dhuhr",
            );

            let deferred = apply_friday_jumuah(&mut data, &catalog, today, &[held].into());
            assert!(deferred.edited.is_empty());
            assert!(deferred.created.is_empty());

            let applied = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());
            assert_eq!(applied.edited, [other]);
            let [replacement] = applied.created.as_slice() else {
                return Err("expected one Jumuah replacement".into());
            };
            assert_eq!(data.starter_keys[replacement], "jumuah_prayer");
            Ok(())
        }

        #[test]
        fn legacy_five_prayers_are_recognised_without_a_jumuah_deed() -> TestResult {
            let today = WerdyDay::new(2026, 12, 4)?;
            let mut data = OwnerData::default();
            for slot in ["fajr", "dhuhr", "asr", "maghrib", "isha"] {
                let id = add(&mut data, None, today, Schedule::EveryDay, slot);
                data.names
                    .insert(id, DeedName::Key(format!("starter-{slot}-on-time")));
            }

            assert!(migrate_legacy_prayers(&mut data));

            assert_eq!(data.starter_keys.len(), 5);
            assert!(data.chosen_sets.contains("five_prayers"));
            Ok(())
        }
    }

    mod move_to_groups {
        use super::super::move_level_deeds_to_groups;
        use std::collections::BTreeSet;
        use werdy_core::{
            CategoryKey, Deed, DeedId, DeedRule, Schedule, SlotKey, Weight, WerdyDay,
        };
        use werdy_store::OwnerData;

        type TestResult = Result<(), Box<dyn std::error::Error>>;

        fn rule(place: &str) -> DeedRule {
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("family"),
                slot: SlotKey::new(place),
                weight: Weight::DEFAULT,
                catch_up: true,
            }
        }

        fn days() -> Result<(WerdyDay, WerdyDay), werdy_core::Error> {
            let today = WerdyDay::new(2026, 11, 26)?;
            Ok((today.previous()?.previous()?, today))
        }

        /// One deed from the parents level deed, added in any time before groups.
        fn owner(start: WerdyDay, key: Option<&str>) -> OwnerData {
            let mut data = OwnerData::default();
            data.deeds
                .push(Deed::new(DeedId(1), start, rule("any_time")));
            data.last_deed_id = 1;
            if let Some(key) = key {
                data.starter_keys.insert(DeedId(1), key.to_owned());
            }
            data
        }

        fn place_on(data: &OwnerData, day: WerdyDay) -> Option<String> {
            data.deeds[0].rule_on(day).map(|rule| rule.slot.0.clone())
        }

        #[test]
        fn starter_changes_edit_owner_rules_under_pins() -> TestResult {
            use werdy_core::{Pin, PinEvent};

            let catalog = werdy_data::builtin()?;
            let (start, today) = days()?;
            let id = DeedId(1);
            for key in ["lv_parents", "fajr_first_row"] {
                let mut data = owner(start, Some(key));
                let pin = PinEvent {
                    from_day: start,
                    by: "mentor".into(),
                    at: 10,
                    weight: Some(Pin::Set(Weight::new(4)?)),
                    catch_up: Some(Pin::Set(true)),
                };
                data.project_deed_pins(data.deeds[0].clone(), vec![pin]);
                if key == "lv_parents" {
                    assert_eq!(
                        move_level_deeds_to_groups(&mut data, &catalog, today, &BTreeSet::new()),
                        [id]
                    );
                    assert_eq!(
                        data.owner_deed(id).unwrap().rule_on(today).unwrap().slot.0,
                        "heart_and_character"
                    );
                } else {
                    super::super::apply_starter_catch_up_defaults(&mut data, &catalog, today)?;
                    assert!(
                        !data
                            .owner_deed(id)
                            .unwrap()
                            .rule_on(today)
                            .unwrap()
                            .catch_up
                    );
                }
                let effective = data.deeds[0].rule_on(today).unwrap();
                assert_eq!(effective.weight.get(), 4);
                assert!(effective.catch_up);
                assert_eq!(
                    data.owner_deed(id).unwrap().rule_on(today).unwrap().weight,
                    Weight::DEFAULT
                );
            }
            Ok(())
        }
        #[test]
        fn a_held_copy_defers_the_move_for_its_whole_starter_key() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let (start, today) = days()?;
            let mut data = owner(start, Some("lv_parents"));
            let copy = DeedId(2);
            let other = DeedId(3);
            data.last_deed_id = other.0;
            data.deeds.extend([
                Deed::new(copy, start.next()?, rule("any_time")),
                Deed::new(other, start, rule("any_time")),
            ]);
            data.starter_keys.insert(copy, "lv_parents".to_owned());
            data.starter_keys.insert(other, "lv_kinship".to_owned());
            let parents_before_move = data.deeds[..2].to_vec();

            let moved = move_level_deeds_to_groups(&mut data, &catalog, today, &[copy].into());

            assert_eq!(moved, [other]);
            assert_eq!(data.deeds[..2], parents_before_move);
            assert_eq!(data.level_group_move_handled, [other].into());
            Ok(())
        }

        #[test]
        fn a_level_deed_in_any_time_moves_to_its_group_from_today() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let (start, today) = days()?;
            let mut data = owner(start, Some("lv_parents"));
            let moved = move_level_deeds_to_groups(&mut data, &catalog, today, &BTreeSet::new());
            assert_eq!(moved, [DeedId(1)]);
            assert_eq!(
                place_on(&data, today).as_deref(),
                Some("heart_and_character")
            );
            assert_eq!(
                place_on(&data, today.previous()?).as_deref(),
                Some("any_time")
            );
            assert_eq!(place_on(&data, start).as_deref(), Some("any_time"));
            Ok(())
        }

        #[test]
        fn running_the_move_again_adds_no_second_rule_version() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let (start, today) = days()?;
            let mut data = owner(start, Some("lv_parents"));
            let held = BTreeSet::new();
            move_level_deeds_to_groups(&mut data, &catalog, today, &held);
            let after_first = data.clone();
            assert!(move_level_deeds_to_groups(&mut data, &catalog, today, &held).is_empty());
            assert!(
                move_level_deeds_to_groups(&mut data, &catalog, today.next()?, &held).is_empty()
            );
            assert_eq!(data, after_first);
            assert_eq!(data.deeds[0].rule_versions().count(), 2);
            Ok(())
        }

        #[test]
        fn moving_back_to_any_time_on_the_same_day_is_preserved() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let (start, today) = days()?;
            let mut data = owner(start, Some("lv_parents"));
            let held = BTreeSet::new();
            assert_eq!(
                move_level_deeds_to_groups(&mut data, &catalog, today, &held),
                [DeedId(1)]
            );
            data.deeds[0].change_rule(today, rule("any_time"))?;
            let after_edit = data.clone();

            assert!(move_level_deeds_to_groups(&mut data, &catalog, today, &held).is_empty());
            assert_eq!(data, after_edit);
            Ok(())
        }

        #[test]
        fn a_deed_the_owner_moved_by_hand_is_left_alone() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let (start, today) = days()?;
            let mut elsewhere = owner(start, Some("lv_parents"));
            elsewhere.deeds[0].change_rule(start.next()?, rule("night"))?;
            let mut back = elsewhere.clone();
            back.deeds[0].change_rule(today, rule("any_time"))?;
            for mut data in [elsewhere, back] {
                let before = data.clone();
                assert!(
                    move_level_deeds_to_groups(&mut data, &catalog, today, &BTreeSet::new())
                        .is_empty()
                );
                assert_eq!(data, before);
            }
            Ok(())
        }

        #[test]
        fn custom_deeds_and_level_deeds_without_a_group_stay_in_any_time() -> TestResult {
            let catalog = werdy_data::builtin()?;
            let (start, today) = days()?;
            for key in [None, Some("lv_general_istighfar"), Some("no_such_key")] {
                let mut data = owner(start, key);
                let before = data.clone();
                assert!(
                    move_level_deeds_to_groups(&mut data, &catalog, today, &BTreeSet::new())
                        .is_empty()
                );
                assert_eq!(data, before, "{key:?}");
            }
            Ok(())
        }
    }
}
