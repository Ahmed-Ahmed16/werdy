//! Pure catalog conversion and set selection.

use std::collections::BTreeSet;

use werdy_core::{
    CategoryKey, Deed, DeedId, DeedRule, PrayerSource, Schedule, SlotKey, Target, Weekday, WerdyDay,
};
use werdy_data::{Catalog, Deed as CatalogDeed, Schedule as CatalogSchedule};
use werdy_store::{DeedName, OwnerData};

mod migrations;
pub(crate) use migrations::{
    FridaySelection, apply_selected_friday_jumuah, copy_hidden_friday_marks, excludes_friday,
};
pub use migrations::{apply_friday_jumuah, migrate_legacy_prayers, move_level_deeds_to_groups};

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
                data.setup.starter_keys.insert(id, key.clone());
            }
        }
    }
    data.setup.first_run_complete = true;
    data.setup.chosen_sets.insert("five_prayers".to_owned());
    Ok(data)
}

/// The deeds that tell a Friday Dhuhr section apart from a Jumuah section
/// (0059): the Jumuah deeds that sit in the Dhuhr slot, and the Dhuhr deeds
/// that the Friday rule hides.
pub fn friday_section_deeds(data: &OwnerData) -> crate::sheet_view::FridayDeeds {
    let Ok(catalog) = crate::editor_data::catalog() else {
        return crate::sheet_view::FridayDeeds::default();
    };
    let ids = |keys: &mut dyn Iterator<Item = &String>| -> Vec<DeedId> {
        let keys: BTreeSet<&String> = keys.collect();
        data.setup
            .starter_keys
            .iter()
            .filter(|(_, key)| keys.contains(key))
            .map(|(id, _)| *id)
            .collect()
    };
    crate::sheet_view::FridayDeeds {
        jumuah: ids(&mut catalog.friday.adds.iter().map(|entry| &entry.deed)),
        hidden_dhuhr: ids(&mut catalog.friday.hidden.iter()),
    }
}

/// Says whether the Dhuhr section of a day is the Jumuah section, by the
/// same rule the sheet uses (see `crate::sheet_view::jumuah_section`), so a
/// reminder names the prayer the way the sheet does.
#[cfg(any(test, target_arch = "wasm32", target_os = "android"))]
pub fn jumuah_section_on(data: &OwnerData, day: WerdyDay) -> bool {
    if day.weekday() != Weekday::Friday {
        return false;
    }
    let sheet = werdy_core::daily_sheet(
        &data.deeds,
        &data.marks,
        day,
        &[],
        data.settings.calendar.clone(),
    );
    crate::sheet_view::jumuah_section(&sheet, &friday_section_deeds(data))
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
        data.setup
            .starter_keys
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
                    data.setup
                        .starter_keys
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
                        .setup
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
                    data.setup
                        .starter_keys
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
        data.setup.level_group_move_handled.insert(id);
    }
    data.setup.starter_keys.insert(id, key.to_owned());
    Some(id)
}

/// Keys a set would add to this sheet. Shared deeds appear once.
pub fn missing_deeds(
    catalog: &Catalog,
    data: &OwnerData,
    selected: &BTreeSet<String>,
) -> Vec<String> {
    let mut seen: BTreeSet<_> = data.setup.starter_keys.values().cloned().collect();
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
                .iter()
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
            data.setup
                .starter_keys
                .insert(DeedId(*id), (*key).to_owned());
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
                    .map(|id| app.data.setup.starter_keys[id].as_str())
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
        data.setup.starter_keys.insert(id, "jumuah_prayer".into());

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
        data.setup
            .starter_keys
            .insert(DeedId(1), "jumuah_prayer".into());
        data.setup
            .starter_keys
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
            CategoryKey, Deed, DeedId, DeedRule, Schedule, SlotKey, Weekday, WerdyDay,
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
                },
            ));
            if let Some(key) = key {
                data.setup.starter_keys.insert(id, key.to_owned());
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
                        data.setup
                            .starter_keys
                            .get(&deed.id)
                            .is_some_and(|stored| stored == key)
                    })
                    .ok_or("missing replacement deed")?;
                let original = catalog.deed(key).ok_or("missing replacement in catalog")?;
                assert!(changes.created.contains(&deed.id));
                assert!(!data.setup.level_group_move_handled.contains(&deed.id));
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
                    data.setup.starter_keys.get(id).map(String::as_str),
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
                data.setup.starter_keys.remove(id);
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
                data.sync.cohort_locked_deeds.insert(locked);
                data.sync.added_by.insert(support, "mentor".to_owned());
                data.sync.deed_keys.insert(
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
            data.setup.starter_keys.remove(replacement);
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
            assert_eq!(data.setup.starter_keys[replacement], "jumuah_prayer");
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
            data.setup
                .starter_keys
                .insert(held, "jumuah_prayer".to_owned());

            let changes = apply_friday_jumuah(&mut data, &catalog, today, &[held].into());

            assert!(changes.edited.is_empty());
            assert!(changes.created.is_empty());

            data.setup.starter_keys.remove(&held);
            let applied = apply_friday_jumuah(&mut data, &catalog, today, &BTreeSet::new());
            assert_eq!(applied.edited, [dhuhr]);
            let [replacement] = applied.created.as_slice() else {
                return Err("expected one Jumuah replacement".into());
            };
            assert_eq!(data.setup.starter_keys[replacement], "jumuah_prayer");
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
            assert_eq!(data.setup.starter_keys[replacement], "jumuah_prayer");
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

            assert_eq!(data.setup.starter_keys.len(), 5);
            assert!(data.setup.chosen_sets.contains("five_prayers"));
            Ok(())
        }
    }

    mod move_to_groups {
        use super::super::move_level_deeds_to_groups;
        use std::collections::BTreeSet;
        use werdy_core::{CategoryKey, Deed, DeedId, DeedRule, Schedule, SlotKey, WerdyDay};
        use werdy_store::OwnerData;

        type TestResult = Result<(), Box<dyn std::error::Error>>;

        fn rule(place: &str) -> DeedRule {
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("family"),
                slot: SlotKey::new(place),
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
                data.setup.starter_keys.insert(DeedId(1), key.to_owned());
            }
            data
        }

        fn place_on(data: &OwnerData, day: WerdyDay) -> Option<String> {
            data.deeds[0].rule_on(day).map(|rule| rule.slot.0.clone())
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
            data.setup
                .starter_keys
                .insert(copy, "lv_parents".to_owned());
            data.setup
                .starter_keys
                .insert(other, "lv_kinship".to_owned());
            let parents_before_move = data.deeds[..2].to_vec();

            let moved = move_level_deeds_to_groups(&mut data, &catalog, today, &[copy].into());

            assert_eq!(moved, [other]);
            assert_eq!(data.deeds[..2], parents_before_move);
            assert_eq!(data.setup.level_group_move_handled, [other].into());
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
