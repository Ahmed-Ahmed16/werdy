//! Mentor changes layered over the owner's dated rules (decision 0055).

use std::collections::BTreeMap;

use crate::deed::RuleVersion;
use crate::{Deed, Weight, WerdyDay};

/// A change to one field. Release restores the owner's current value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Pin<T> {
    Set(T),
    Release,
}

/// Same server supplied user id as a cohort deed's added_by field.
pub type PinAuthor = String;

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PinEvent {
    pub from_day: WerdyDay,
    pub weight: Option<Pin<Weight>>,
    pub catch_up: Option<Pin<bool>>,
    pub by: PinAuthor,
    /// Server receipt time in Unix milliseconds.
    pub at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinInfo<T> {
    pub value: T,
    pub by: PinAuthor,
    pub from_day: WerdyDay,
    /// Server receipt time in Unix milliseconds.
    pub at: u64,
}

impl<T: Copy> Pin<T> {
    fn value(self) -> Option<T> {
        match self {
            Self::Set(value) => Some(value),
            Self::Release => None,
        }
    }
}

/// Returns the last eligible event for each field in stream order.
/// A release ends the search for its field.
pub fn pinned_by(
    created_on: WerdyDay,
    events: &[PinEvent],
    day: WerdyDay,
) -> (Option<PinInfo<Weight>>, Option<PinInfo<bool>>) {
    fn field<T: Copy>(
        events: &[PinEvent],
        created_on: WerdyDay,
        day: WerdyDay,
        select: impl Fn(&PinEvent) -> Option<Pin<T>>,
    ) -> Option<PinInfo<T>> {
        let (event, pin) = events
            .iter()
            .rev()
            .filter(|event| (created_on..=day).contains(&event.from_day))
            .find_map(|event| Some((event, select(event)?)))?;
        Some(PinInfo {
            value: pin.value()?,
            by: event.by.clone(),
            from_day: event.from_day,
            at: event.at,
        })
    }
    (
        field(events, created_on, day, |e| e.weight),
        field(events, created_on, day, |e| e.catch_up),
    )
}

pub struct PinProjection {
    pub deed: Deed,
    /// Stream indices of events before creation or without a field change.
    pub ignored: Vec<usize>,
}

/// Merges the owner timeline and the two mentor fields in day order.
/// Stream position breaks ties even when mentors' werdy days differ.
pub fn project_pins(owner: &Deed, events: &[PinEvent]) -> PinProjection {
    let mut deed = owner.clone();
    let mut ignored = Vec::new();
    if events.is_empty() {
        return PinProjection { deed, ignored };
    }

    let mut boundaries = BTreeMap::<_, Vec<_>>::new();
    for (index, event) in events.iter().enumerate() {
        if event.from_day < owner.created_on()
            || (event.weight.is_none() && event.catch_up.is_none())
        {
            ignored.push(index);
        } else {
            boundaries
                .entry(event.from_day)
                .or_default()
                .push((index, event));
        }
    }
    for (day, _) in owner.rule_versions() {
        boundaries.entry(day).or_default();
    }

    let mut rules = owner.rule_versions().peekable();
    let mut raw = &owner.first_rule.rule;
    let mut weight = None;
    let mut catch_up = None;
    deed.later_rules.clear();
    for (day, starting) in boundaries {
        if let Some((_, rule)) = rules.next_if(|(start, _)| *start == day) {
            raw = rule;
        }
        for (index, event) in starting {
            update(&mut weight, index, event.weight);
            update(&mut catch_up, index, event.catch_up);
        }
        let mut rule = raw.clone();
        if let Some(value) = weight.and_then(|(_, pin)| pin.value()) {
            rule.weight = value;
        }
        if let Some(value) = catch_up.and_then(|(_, pin)| pin.value()) {
            rule.catch_up = value;
        }
        if day == deed.created_on() {
            deed.first_rule.rule = rule;
        } else {
            deed.later_rules.push(RuleVersion {
                from_day: day,
                rule,
            });
        }
    }
    PinProjection { deed, ignored }
}

fn update<T>(current: &mut Option<(usize, Pin<T>)>, index: usize, change: Option<Pin<T>>) {
    if let Some(pin) = change
        && current
            .as_ref()
            .is_none_or(|(previous, _)| *previous < index)
    {
        *current = Some((index, pin));
    }
}
