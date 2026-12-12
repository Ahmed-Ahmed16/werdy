//! Local deed ids paired with their lasting wire ids.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use werdy_core::DeedId;

use crate::rows::DeedKey;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Binding {
    pub(crate) local: DeedId,
    pub(crate) remote: DeedKey,
}

/// The saved list of bindings, with two maps for lookups by either side.
///
/// The list is what gets saved, in the same JSON as before, so old saved
/// engines still load. The maps are rebuilt on load and kept in step with the
/// list. Each map points at the first binding for its id, which is the one a
/// search from the start of the list would find.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bindings {
    list: Vec<Binding>,
    by_local: BTreeMap<DeedId, usize>,
    by_remote: BTreeMap<DeedKey, usize>,
}

impl Bindings {
    fn from_list(list: Vec<Binding>) -> Self {
        let mut bindings = Self {
            list,
            ..Self::default()
        };
        bindings.reindex();
        bindings
    }

    fn reindex(&mut self) {
        self.by_local.clear();
        self.by_remote.clear();
        for (at, binding) in self.list.iter().enumerate() {
            self.by_local.entry(binding.local).or_insert(at);
            self.by_remote.entry(binding.remote.clone()).or_insert(at);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    /// Drops every binding added after the first `len`.
    pub(crate) fn truncate(&mut self, len: usize) {
        if len >= self.list.len() {
            return;
        }
        self.list.truncate(len);
        self.by_local.retain(|_, at| *at < len);
        self.by_remote.retain(|_, at| *at < len);
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Binding> {
        self.list.iter()
    }

    pub(crate) fn push(&mut self, local: DeedId, remote: DeedKey) {
        let at = self.list.len();
        self.by_local.entry(local).or_insert(at);
        self.by_remote.entry(remote.clone()).or_insert(at);
        self.list.push(Binding { local, remote });
    }

    /// The wire id of the first binding for `local`.
    pub(crate) fn remote_of(&self, local: DeedId) -> Option<&DeedKey> {
        let at = *self.by_local.get(&local)?;
        self.list.get(at).map(|binding| &binding.remote)
    }

    /// The local id of the first binding for `remote`.
    pub(crate) fn local_of(&self, remote: &DeedKey) -> Option<DeedId> {
        let at = *self.by_remote.get(remote)?;
        self.list.get(at).map(|binding| binding.local)
    }

    pub(crate) fn has_local(&self, local: DeedId) -> bool {
        self.by_local.contains_key(&local)
    }

    /// Changes wire ids in place, then rebuilds the maps.
    pub(crate) fn update_remotes(&mut self, mut update: impl FnMut(&mut DeedKey)) {
        for binding in &mut self.list {
            update(&mut binding.remote);
        }
        self.reindex();
    }
}

impl Serialize for Bindings {
    fn serialize<S: serde::Serializer>(&self, output: S) -> Result<S::Ok, S::Error> {
        self.list.serialize(output)
    }
}

impl<'de> Deserialize<'de> for Bindings {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        Vec::<Binding>::deserialize(input).map(Self::from_list)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn key(install: &str, sequence: u64) -> DeedKey {
        DeedKey {
            install: install.to_owned(),
            sequence,
        }
    }

    fn sample() -> Bindings {
        let mut bindings = Bindings::default();
        bindings.push(DeedId(1), key("a", 1));
        bindings.push(DeedId(2), key("b", 7));
        bindings
    }

    #[test]
    fn lookups_find_both_sides() {
        let bindings = sample();
        assert_eq!(bindings.remote_of(DeedId(2)), Some(&key("b", 7)));
        assert_eq!(bindings.local_of(&key("a", 1)), Some(DeedId(1)));
        assert_eq!(bindings.remote_of(DeedId(3)), None);
        assert_eq!(bindings.local_of(&key("a", 2)), None);
        assert!(bindings.has_local(DeedId(1)));
        assert!(!bindings.has_local(DeedId(9)));
    }

    #[test]
    fn saves_as_the_plain_list() {
        let json = serde_json::to_string(&sample()).unwrap();
        assert_eq!(
            json,
            r#"[{"local":1,"remote":{"install":"a","sequence":1}},{"local":2,"remote":{"install":"b","sequence":7}}]"#
        );
        let loaded: Bindings = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.list, sample().list);
        assert_eq!(loaded.remote_of(DeedId(1)), Some(&key("a", 1)));
        assert_eq!(loaded.local_of(&key("b", 7)), Some(DeedId(2)));
    }

    #[test]
    fn first_binding_wins_like_a_search_from_the_start() {
        let json = r#"[
            {"local":1,"remote":{"install":"a","sequence":1}},
            {"local":1,"remote":{"install":"a","sequence":2}},
            {"local":2,"remote":{"install":"a","sequence":1}}
        ]"#;
        let loaded: Bindings = serde_json::from_str(json).unwrap();
        assert_eq!(loaded.remote_of(DeedId(1)), Some(&key("a", 1)));
        assert_eq!(loaded.local_of(&key("a", 1)), Some(DeedId(1)));
        assert_eq!(loaded.local_of(&key("a", 2)), Some(DeedId(1)));
        assert_eq!(loaded.remote_of(DeedId(2)), Some(&key("a", 1)));

        let mut pushed = Bindings::default();
        pushed.push(DeedId(1), key("a", 1));
        pushed.push(DeedId(1), key("a", 2));
        assert_eq!(pushed.remote_of(DeedId(1)), Some(&key("a", 1)));
        assert_eq!(pushed.local_of(&key("a", 2)), Some(DeedId(1)));
    }

    #[test]
    fn truncate_forgets_later_bindings_and_keeps_earlier_ones() {
        let mut bindings = sample();
        let kept = bindings.len() - 1;
        let last = bindings.iter().last().cloned().unwrap();
        bindings.truncate(kept);
        assert_eq!(bindings.len(), kept);
        assert_eq!(
            bindings.remote_of(last.local).is_some(),
            bindings.iter().any(|b| b.local == last.local)
        );
        assert_eq!(
            bindings.local_of(&last.remote).is_some(),
            bindings.iter().any(|b| b.remote == last.remote)
        );
        for binding in bindings.iter() {
            assert!(bindings.remote_of(binding.local).is_some());
            assert!(bindings.local_of(&binding.remote).is_some());
        }
        let before = bindings.clone();
        bindings.truncate(kept + 5);
        assert_eq!(bindings.len(), before.len());
    }

    #[test]
    fn truncate_keeps_the_first_binding_of_a_repeated_id() {
        let mut bindings = sample();
        bindings.push(DeedId(1), key("c", 3));
        bindings.push(DeedId(9), key("a", 1));
        bindings.push(DeedId(10), key("d", 4));
        bindings.truncate(4);
        assert_eq!(bindings.remote_of(DeedId(1)), Some(&key("a", 1)));
        assert_eq!(bindings.local_of(&key("a", 1)), Some(DeedId(1)));
        assert_eq!(bindings.local_of(&key("c", 3)), Some(DeedId(1)));
        assert_eq!(bindings.remote_of(DeedId(9)), Some(&key("a", 1)));
        assert_eq!(bindings.remote_of(DeedId(10)), None);
        assert_eq!(bindings.local_of(&key("d", 4)), None);
        bindings.truncate(2);
        assert_eq!(bindings.remote_of(DeedId(9)), None);
        assert_eq!(bindings.local_of(&key("c", 3)), None);
        assert_eq!(bindings.remote_of(DeedId(1)), Some(&key("a", 1)));
    }

    #[test]
    fn updated_remotes_are_found_by_their_new_key() {
        let mut bindings = sample();
        bindings.update_remotes(|remote| {
            if remote.install == "a" {
                remote.install = "c".to_owned();
            }
        });
        assert_eq!(bindings.local_of(&key("c", 1)), Some(DeedId(1)));
        assert_eq!(bindings.local_of(&key("a", 1)), None);
        assert_eq!(bindings.remote_of(DeedId(1)), Some(&key("c", 1)));
    }
}
