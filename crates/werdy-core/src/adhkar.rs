//! How a morning or evening adhkar list is read (issue #528). No screen, no
//! storage and no clock.

use std::collections::BTreeMap;

/// One dhikr of a list, in the order the list shows it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListDhikr {
    /// Stable dhikr key.
    pub key: String,
    /// How many times to say it.
    pub target: u32,
    /// Whether the list needs it to be finished. The hundreds usually not.
    pub required: bool,
    /// Taps go on counting past `target`, as the hundreds do: a person may
    /// say them more than a hundred times. It is read once it reaches
    /// `target`, as any dhikr is.
    pub open: bool,
}

/// One dhikr as it was before a tap, a check or an uncheck.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct ReadingStep {
    key: String,
    count: u32,
    before_check: Option<u32>,
    /// Taken back together with the step before it.
    #[cfg_attr(feature = "serde", serde(default))]
    joined: bool,
}

/// What a person has read of one list.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default)
)]
pub struct ListProgress {
    counts: BTreeMap<String, u32>,
    /// The count each dhikr had before the circle marked it.
    before_check: BTreeMap<String, u32>,
    /// Oldest first.
    steps: Vec<ReadingStep>,
    /// The dhikr touched last.
    last: Option<String>,
}

impl ListProgress {
    /// How many steps Undo can take back. Older steps are dropped, so a
    /// count far past its target does not grow the saved day without end.
    pub const MAX_STEPS: usize = 300;

    /// How many times this dhikr is said so far. A stored count over the
    /// target, such as after the target was lowered, reads as the target.
    pub fn count(&self, dhikr: &ListDhikr) -> u32 {
        let stored = self.counts.get(&dhikr.key).copied().unwrap_or(0);
        stored.min(dhikr.target)
    }

    /// Whether the count is reached.
    pub fn is_read(&self, dhikr: &ListDhikr) -> bool {
        self.count(dhikr) == dhikr.target
    }

    /// Every tap so far. Above `target` only for an open dhikr.
    pub fn total(&self, dhikr: &ListDhikr) -> u32 {
        let stored = self.counts.get(&dhikr.key).copied().unwrap_or(0);
        if dhikr.open {
            stored
        } else {
            stored.min(dhikr.target)
        }
    }

    /// An open dhikr said more times than its target.
    pub fn is_beyond(&self, dhikr: &ListDhikr) -> bool {
        dhikr.open && self.total(dhikr) > dhikr.target
    }

    /// Counts once. Nothing happens at the target or for an unknown key.
    pub fn tap(&mut self, list: &[ListDhikr], key: &str) {
        let Some(dhikr) = find(list, key) else {
            return;
        };
        if dhikr.open || !self.is_read(dhikr) {
            self.remember(dhikr);
            let total = self.total(dhikr).saturating_add(1);
            self.counts.insert(dhikr.key.clone(), total);
        }
    }

    /// The circle: marks an unread dhikr read in full, or takes a read one
    /// back to the count it had before the circle marked it.
    pub fn toggle_read(&mut self, list: &[ListDhikr], key: &str) {
        let Some(dhikr) = find(list, key) else {
            return;
        };
        self.remember(dhikr);
        let count = if self.is_read(dhikr) {
            self.before_check.remove(key).unwrap_or(0)
        } else {
            self.before_check.insert(key.to_owned(), self.count(dhikr));
            dhikr.target
        };
        self.counts.insert(dhikr.key.clone(), count);
    }

    /// Marks every unread dhikr of `part` as its circle would. One Undo
    /// takes all of it back.
    pub fn check_all(&mut self, part: &[ListDhikr]) {
        let mut joined = false;
        for dhikr in part {
            if self.is_read(dhikr) {
                continue;
            }
            self.toggle_read(part, &dhikr.key);
            if let Some(step) = self.steps.last_mut() {
                step.joined = joined;
            }
            joined = true;
        }
    }

    /// Whether there is a step to take back.
    pub fn can_undo(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Takes back the last step, or every step of a check all, and returns
    /// the key of the earliest dhikr taken back.
    /// Steps of a dhikr that left the list are dropped.
    pub fn undo(&mut self, list: &[ListDhikr]) -> Option<String> {
        let mut undone = None;
        while let Some(step) = self.steps.pop() {
            if find(list, &step.key).is_none() {
                if !step.joined && undone.is_some() {
                    break;
                }
                continue;
            }
            self.counts.insert(step.key.clone(), step.count);
            match step.before_check {
                Some(count) => self.before_check.insert(step.key.clone(), count),
                None => self.before_check.remove(&step.key),
            };
            self.last = Some(step.key.clone());
            undone = Some(step.key);
            if !step.joined {
                break;
            }
        }
        undone
    }

    /// How many required dhikr are read, and how many there are.
    pub fn read_and_total(&self, list: &[ListDhikr]) -> (usize, usize) {
        let required = list.iter().filter(|dhikr| dhikr.required);
        let read = required.clone().filter(|dhikr| self.is_read(dhikr));
        (read.count(), required.count())
    }

    /// Whether every required dhikr is read.
    pub fn is_finished(&self, list: &[ListDhikr]) -> bool {
        let (read, total) = self.read_and_total(list);
        read == total
    }

    /// The dhikr to move to once `reached` is read, if any.
    ///
    /// From a required dhikr, the next unread required one after it. From
    /// one of the optional hundreds, the next unread hundred, else the next
    /// unread required one. Both wrap around the list.
    pub fn next_after<'a>(&self, list: &'a [ListDhikr], reached: &str) -> Option<&'a str> {
        let at = list.iter().position(|dhikr| dhikr.key == reached)?;
        let (before, from_reached) = list.split_at(at);
        let mut unread = from_reached
            .iter()
            .skip(1)
            .chain(before)
            .filter(|dhikr| !self.is_read(dhikr));
        let optional = if list[at].required {
            None
        } else {
            unread.clone().find(|dhikr| !dhikr.required)
        };
        optional
            .or_else(|| unread.find(|dhikr| dhikr.required))
            .map(|dhikr| dhikr.key.as_str())
    }

    /// The dhikr that Continue opens, if any: the one touched last if it is
    /// unread, else the next one after it. With none touched, the first
    /// unread one the list needs.
    pub fn resume<'a>(&self, list: &'a [ListDhikr]) -> Option<&'a str> {
        match self.last.as_deref().and_then(|key| find(list, key)) {
            Some(dhikr) if self.is_read(dhikr) => self.next_after(list, &dhikr.key),
            Some(dhikr) => Some(&dhikr.key),
            None => list
                .iter()
                .find(|dhikr| dhikr.required && !self.is_read(dhikr))
                .map(|dhikr| dhikr.key.as_str()),
        }
    }

    /// Notes the dhikr as it is now, before a step changes it.
    fn remember(&mut self, dhikr: &ListDhikr) {
        self.last = Some(dhikr.key.clone());
        self.steps.push(ReadingStep {
            key: dhikr.key.clone(),
            count: self.total(dhikr),
            before_check: self.before_check.get(&dhikr.key).copied(),
            joined: false,
        });
        if self.steps.len() > Self::MAX_STEPS {
            let extra = self.steps.len() - Self::MAX_STEPS;
            self.steps.drain(..extra);
        }
    }
}

fn find<'a>(list: &'a [ListDhikr], key: &str) -> Option<&'a ListDhikr> {
    list.iter().find(|dhikr| dhikr.key == key)
}

/// The plain form of a text: without U+064B to U+0652, U+0670 and U+0640.
pub fn without_tashkil(text: &str) -> String {
    text.chars()
        .filter(|ch| !matches!(ch, '\u{064B}'..='\u{0652}' | '\u{0670}' | '\u{0640}'))
        .collect()
}
