//! A one time index that answers `rows.contains(row)` without a full scan.

use std::collections::BTreeMap;

/// Answers the same question as `rows.contains(row)`, with one map lookup.
///
/// `key` must give equal rows equal keys. Rows whose key an earlier row
/// already has go to a side list that is searched in full, so the answer stays
/// exact even then. In practice keys are unique and that list is empty.
pub(crate) struct Lookup<'a, K, V> {
    first: BTreeMap<K, &'a V>,
    rest: Vec<&'a V>,
}

impl<'a, K: Ord, V: PartialEq> Lookup<'a, K, V> {
    pub(crate) fn new(rows: &'a [V], key: impl Fn(&'a V) -> K) -> Self {
        let mut first = BTreeMap::new();
        let mut rest = Vec::new();
        for row in rows {
            match first.entry(key(row)) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(row);
                }
                std::collections::btree_map::Entry::Occupied(_) => rest.push(row),
            }
        }
        Self { first, rest }
    }

    /// True when some row equals `row`. `key` is the key of `row`.
    pub(crate) fn contains(&self, key: &K, row: &V) -> bool {
        self.first.get(key).is_some_and(|found| *found == row) || self.rest.contains(&row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_a_full_scan() {
        let rows = [(1, 'a'), (2, 'b'), (1, 'c'), (3, 'd'), (1, 'a')];
        let lookup = Lookup::new(&rows, |row| row.0);
        for probe in [(1, 'a'), (1, 'c'), (1, 'z'), (2, 'b'), (2, 'a'), (4, 'a')] {
            assert_eq!(
                lookup.contains(&probe.0, &probe),
                rows.contains(&probe),
                "{probe:?}"
            );
        }
    }

    #[test]
    fn empty_rows_contain_nothing() {
        let rows: [(u8, char); 0] = [];
        let lookup = Lookup::new(&rows, |row| row.0);
        assert!(!lookup.contains(&1, &(1, 'a')));
    }
}
