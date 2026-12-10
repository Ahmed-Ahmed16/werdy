//! A made up cohort for the demo and for tests. Real cohorts come from the
//! backed source behind the same trait.

use std::collections::BTreeSet;

use werdy_core::{Deed, DeedId, Mark, MarkEntry, Pin, PinEvent, Weight, WerdyDay};
use werdy_store::{DeedName, OwnerData};

use super::{CohortError, CohortInfo, CohortSource, DeedScope, NewDeed, StudentInfo};

const HISTORY_DAYS: usize = 45;
/// Starter deeds every made up student has: the five prayers, their sunnah and
/// three more.
const DEED_KEYS: [&str; 13] = [
    "fajr_on_time",
    "dhuhr_on_time",
    "asr_on_time",
    "maghrib_on_time",
    "isha_on_time",
    "sunnah_before_fajr",
    "sunnah_before_dhuhr",
    "sunnah_after_dhuhr",
    "sunnah_after_maghrib",
    "sunnah_after_isha",
    "quran_reading",
    "morning_adhkar",
    "fasting_monday_thursday",
];
/// Deeds a made up Support person added, so the lock shows.
const SUPPORT_KEYS: [&str; 2] = ["quran_reading", "fasting_monday_thursday"];

/// (cohort, name, how steady they are out of 100, days of silence before today)
const STUDENTS: [(usize, &str, u64, usize); 9] = [
    (0, "يوسف", 55, 2),
    (0, "خالد", 40, 4),
    (0, "مريم", 93, 0),
    (0, "عمر", 87, 0),
    (0, "سارة", 76, 0),
    (0, "حمزة", 64, 0),
    (1, "عائشة", 95, 0),
    (1, "بلال", 58, 0),
    (1, "زينب", 81, 0),
];
const STUDENTS_EN: [&str; 9] = [
    "Yusuf", "Khalid", "Maryam", "Omar", "Sara", "Hamza", "Aisha", "Bilal", "Zaynab",
];

fn mix(seed: u64) -> u64 {
    let mut value = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    value ^= value >> 29;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^ (value >> 32)
}

fn days_before(mut day: WerdyDay, count: usize) -> WerdyDay {
    for _ in 0..count {
        day = day.previous().unwrap_or(day);
    }
    day
}

pub struct FakeCohorts {
    cohorts: Vec<CohortInfo>,
    students: Vec<StudentInfo>,
    me_in_cohort: Option<String>,
}

impl FakeCohorts {
    /// Two cohorts, nine students, history ending yesterday.
    pub fn demo(today: WerdyDay, english: bool) -> Self {
        let cohorts: Vec<_> = (1..=2)
            .map(|number| CohortInfo {
                id: format!("cohort-{number}"),
                name: if english {
                    format!("Cohort {number}")
                } else {
                    format!("الدفعة {}", ["١", "٢"][number - 1])
                },
            })
            .collect();
        let students = STUDENTS
            .iter()
            .enumerate()
            .filter_map(|(index, (cohort, name, steady, silent))| {
                let mut student = student(
                    index as u64 + 1,
                    if english { STUDENTS_EN[index] } else { name },
                    &cohorts[*cohort].id,
                    *steady,
                    *silent,
                    today,
                )?;
                student.id = format!("student-{}", index + 1);
                Some(student)
            })
            .collect();
        Self {
            me_in_cohort: cohorts.first().map(|cohort| cohort.name.clone()),
            cohorts,
            students,
        }
    }

    /// A source with nobody in it, like a person who follows no cohort.
    #[cfg(test)]
    pub fn empty() -> Self {
        Self {
            cohorts: Vec::new(),
            students: Vec::new(),
            me_in_cohort: None,
        }
    }
}

fn student(
    seed: u64,
    name: &str,
    cohort: &str,
    steady: u64,
    silent: usize,
    today: WerdyDay,
) -> Option<StudentInfo> {
    let catalog = crate::editor_data::catalog().ok()?;
    let mut records = OwnerData {
        first_run_complete: true,
        settings: crate::demo::demo_settings().ok()?,
        ..OwnerData::default()
    };
    let mut support_deeds = BTreeSet::new();
    for key in DEED_KEYS {
        let catalog_deed = catalog.deed(key)?;
        let rule = crate::starter::rule(catalog_deed)?;
        let id = records.next_deed_id();
        records.last_deed_id = id.0;
        records
            .deeds
            .push(Deed::new(id, days_before(today, HISTORY_DAYS + 1), rule));
        records
            .names
            .insert(id, DeedName::Key(catalog_deed.name.clone()));
        records.starter_keys.insert(id, key.to_owned());
        if SUPPORT_KEYS.contains(&key) {
            support_deeds.insert(id);
        }
    }
    for offset in (1..=HISTORY_DAYS).rev() {
        if offset <= silent {
            continue;
        }
        let day = days_before(today, offset);
        for deed in &records.deeds {
            if !deed.is_due_on(day, &records.settings.calendar, &records.marks) {
                continue;
            }
            let roll = mix(seed * 1_000_003 + deed.id.0 * 997 + offset as u64) % 100;
            let mark = if roll < steady {
                Mark::Done
            } else if roll < steady + (100 - steady) / 3 {
                Mark::partial_without_target()
            } else if roll < steady + (100 - steady) * 2 / 3 {
                Mark::Missed
            } else {
                continue;
            };
            records
                .marks
                .insert((deed.id, day), MarkEntry::new(mark, day));
        }
    }
    Some(StudentInfo {
        id: String::new(),
        name: name.to_owned(),
        cohort: cohort.to_owned(),
        records,
        support_deeds,
    })
}

impl CohortSource for FakeCohorts {
    fn cohorts(&self) -> Vec<CohortInfo> {
        self.cohorts.clone()
    }

    fn students(&self, cohort: &str) -> Vec<StudentInfo> {
        self.students
            .iter()
            .filter(|student| student.cohort == cohort)
            .cloned()
            .collect()
    }

    fn add_deed(
        &mut self,
        scope: &DeedScope,
        deed: NewDeed,
        today: WerdyDay,
    ) -> Result<usize, CohortError> {
        if matches!(&deed.name, DeedName::Text(text) if text.trim().is_empty()) {
            return Err(CohortError::EmptyName);
        }
        let wanted = |student: &StudentInfo| match scope {
            DeedScope::Cohort(id) => student.cohort == *id,
            DeedScope::Student(id) => student.id == *id,
        };
        let mut found = false;
        let mut added = 0;
        for student in self.students.iter_mut().filter(|student| wanted(student)) {
            found = true;
            if deed
                .starter_key
                .as_deref()
                .is_some_and(|key| crate::cohort::tracks_starter(&student.records, key, today))
            {
                if matches!(scope, DeedScope::Student(_)) {
                    return Err(CohortError::AlreadyTracked);
                }
                continue;
            }
            let id = student.records.next_deed_id();
            student.records.last_deed_id = id.0;
            student
                .records
                .deeds
                .push(Deed::new(id, today, deed.rule.clone()));
            student.records.names.insert(id, deed.name.clone());
            if let Some(key) = &deed.starter_key {
                student.records.starter_keys.insert(id, key.clone());
            }
            student.support_deeds.insert(id);
            added += 1;
        }
        if found {
            Ok(added)
        } else {
            Err(CohortError::UnknownStudent)
        }
    }

    fn rename_deed(&mut self, student: &str, deed: DeedId, name: &str) -> Result<(), CohortError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CohortError::EmptyName);
        }
        let student = self
            .students
            .iter_mut()
            .find(|candidate| candidate.id == student)
            .ok_or(CohortError::UnknownStudent)?;
        let slot = student
            .records
            .names
            .get_mut(&deed)
            .ok_or(CohortError::UnknownDeed)?;
        *slot = DeedName::Text(name.to_owned());
        Ok(())
    }

    fn tune_deed(
        &mut self,
        student: &str,
        deed: DeedId,
        today: WerdyDay,
        weight: Option<Pin<Weight>>,
        catch_up: Option<Pin<bool>>,
    ) -> Result<(), CohortError> {
        let student = self
            .students
            .iter_mut()
            .find(|candidate| candidate.id == student)
            .ok_or(CohortError::UnknownStudent)?;
        let records = &mut student.records;
        let owner = records
            .owner_deed(deed)
            .cloned()
            .ok_or(CohortError::UnknownDeed)?;
        if today < owner.created_on() {
            return Err(CohortError::UnknownDeed);
        }
        if weight.is_none() && catch_up.is_none() {
            return Err(CohortError::Unavailable);
        }
        let mut events = records.pin_events.get(&deed).cloned().unwrap_or_default();
        events.push(PinEvent {
            from_day: today,
            weight,
            catch_up,
            by: super::DEMO_MENTOR_ID.into(),
            at: crate::platform::change_time(),
        });
        records.project_deed_pins(owner, events);
        Ok(())
    }

    fn archive_deed(
        &mut self,
        student: &str,
        deed: DeedId,
        today: WerdyDay,
    ) -> Result<(), CohortError> {
        let student = self
            .students
            .iter_mut()
            .find(|candidate| candidate.id == student)
            .ok_or(CohortError::UnknownStudent)?;
        let mut owner = student
            .records
            .owner_deed(deed)
            .cloned()
            .ok_or(CohortError::UnknownDeed)?;
        owner.archive(today).map_err(CohortError::Day)?;
        student.records.replace_owner_deed(owner);
        Ok(())
    }

    fn locked_deeds(&self, own: &OwnerData) -> BTreeSet<DeedId> {
        own.starter_keys
            .iter()
            .filter(|(_, key)| SUPPORT_KEYS.contains(&key.as_str()))
            .map(|(id, _)| *id)
            .collect()
    }

    fn my_cohort(&self) -> Option<String> {
        self.me_in_cohort.clone()
    }
}
