//! Numbers worked out from the owner's data, kept until their inputs change.
//!
//! `Versioned` wraps the data and gives it a new revision on every mutable
//! borrow, so a change can never slip past the caches. `Memo` keeps one value
//! with the key it was built for, and builds it again only for a new key.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};

/// Revisions are unique across the whole program, so two copies of the data
/// share a revision only while they hold the same contents.
static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

fn fresh_revision() -> u64 {
    NEXT_REVISION.fetch_add(1, Ordering::Relaxed)
}

/// A value whose revision changes whenever it may have changed.
///
/// Reading goes through `Deref` and keeps the revision. Any mutable borrow
/// goes through `DerefMut` and takes a new one, even when the caller then
/// changes nothing. A spare rebuild is cheap; a stale number is a bug.
#[derive(Clone, Debug)]
pub struct Versioned<T> {
    value: T,
    revision: u64,
}

impl<T> Versioned<T> {
    pub fn new(value: T) -> Self {
        Self {
            value,
            revision: fresh_revision(),
        }
    }

    /// Changes whenever the value may have changed.
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

impl<T> Deref for Versioned<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Versioned<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.revision = fresh_revision();
        &mut self.value
    }
}

impl<T: Default> Default for Versioned<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> From<T> for Versioned<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

/// Two copies are equal when their values are; the revision is bookkeeping.
impl<T: PartialEq> PartialEq for Versioned<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: PartialEq> PartialEq<T> for Versioned<T> {
    fn eq(&self, other: &T) -> bool {
        self.value == *other
    }
}

/// One cached value and the key it was built for.
pub struct Memo<K, V> {
    slot: RefCell<Option<(K, V)>>,
    /// How many times the value was built, for tests.
    #[cfg(test)]
    builds: std::cell::Cell<usize>,
}

impl<K: PartialEq, V: Clone> Memo<K, V> {
    /// The value for `key`, built with `build` only when the key is new.
    pub fn get(&self, key: K, build: impl FnOnce() -> V) -> V {
        if let Some(value) = self.peek(&key) {
            return value;
        }
        #[cfg(test)]
        self.builds.set(self.builds.get() + 1);
        let value = build();
        self.slot.replace(Some((key, value.clone())));
        value
    }

    /// The cached value, only if it was built for `key`.
    pub fn peek(&self, key: &K) -> Option<V> {
        let slot = self.slot.borrow();
        let (cached, value) = slot.as_ref()?;
        (cached == key).then(|| value.clone())
    }

    /// How many times the value was built.
    #[cfg(test)]
    pub fn builds(&self) -> usize {
        self.builds.get()
    }
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self {
            slot: RefCell::new(None),
            #[cfg(test)]
            builds: std::cell::Cell::new(0),
        }
    }
}

/// A copy starts with the same cached value; it stays right because the
/// key holds every input.
impl<K: Clone, V: Clone> Clone for Memo<K, V> {
    fn clone(&self) -> Self {
        Self {
            slot: RefCell::new(self.slot.borrow().clone()),
            #[cfg(test)]
            builds: std::cell::Cell::new(self.builds.get()),
        }
    }
}

impl<K, V> std::fmt::Debug for Memo<K, V> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Memo")
    }
}

/// A cache never makes two states differ.
impl<K, V> PartialEq for Memo<K, V> {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Memo, Versioned};

    #[test]
    fn reading_keeps_the_revision_and_a_mutable_borrow_changes_it() {
        let mut value = Versioned::new(vec![1]);
        let first = value.revision();
        assert_eq!(value.len(), 1);
        assert_eq!(value.revision(), first);
        value.push(2);
        assert_ne!(value.revision(), first);
    }

    #[test]
    fn a_copy_keeps_the_revision_until_either_side_changes() {
        let mut original = Versioned::new(vec![1]);
        let copy = original.clone();
        assert_eq!(copy.revision(), original.revision());
        original.push(2);
        assert_ne!(copy.revision(), original.revision());
    }

    #[test]
    fn new_values_never_share_a_revision() {
        assert_ne!(Versioned::new(0).revision(), Versioned::new(0).revision());
    }

    #[test]
    fn equality_ignores_the_revision() {
        let mut changed = Versioned::new(1);
        *changed = 1;
        assert_eq!(changed, Versioned::new(1));
        assert_eq!(changed, 1);
    }

    #[test]
    fn a_memo_builds_once_per_key() {
        let memo = Memo::default();
        assert_eq!(memo.get(1, || "one"), "one");
        assert_eq!(memo.get(1, || "other"), "one");
        assert_eq!(memo.builds(), 1);
        assert_eq!(memo.get(2, || "two"), "two");
        assert_eq!(memo.builds(), 2);
        assert_eq!(memo.peek(&1), None);
        assert_eq!(memo.peek(&2), Some("two"));
    }
}
