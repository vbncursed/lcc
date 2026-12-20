//! Hash indexes of the key line (first column / first row) of lookup tables.
//!
//! Keys follow Excel's exact-match rules: numbers compare on their 15
//! significant digits (`-0 == 0`), text case-insensitively; numbers, text and
//! booleans never match each other; empty cells and errors are not indexed.
//!
//! An index only maps a key to the position of its first occurrence, so it
//! holds no cell values. Indexes over constant-only tables are built once and
//! shared by all evaluators of a [`crate::Model`] ([`LookupCaches`]); every
//! other table gets a per-evaluation index (see `Evaluator::lookup_index`).

use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use crate::coerce::{lower_chars, round15};
use crate::model::{FastHasher, SheetId};
use crate::value::Value;

/// Normalised lookup key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    /// Bits of the 15-digit rounded number, `-0` folded into `0`.
    Num(u64),
    Bool(bool),
    /// Lower-cased text.
    Text(Box<str>),
}

impl Key {
    /// Key of a cell value; `None` for empty cells and errors.
    pub(crate) fn of(v: &Value) -> Option<Self> {
        match v {
            Value::Number(n) => Some(Self::Num((round15(*n) + 0.0).to_bits())),
            Value::Bool(b) => Some(Self::Bool(*b)),
            Value::Text(s) => Some(Self::Text(lower_chars(s).collect::<String>().into())),
            Value::Empty | Value::Error(_) => None,
        }
    }
}

/// Identifies the key line of a table: vertical tables (`VLOOKUP`) index the
/// column `line` over rows `start..=end`, horizontal ones the row `line` over
/// columns `start..=end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct IndexKey {
    pub sheet: SheetId,
    pub vertical: bool,
    pub line: u32,
    pub start: u32,
    pub end: u32,
}

impl IndexKey {
    /// Sheet column and row of the 1-based `offset` along the key line.
    pub(crate) fn pos(&self, offset: u32) -> (u32, u32) {
        let along = self.start + offset - 1;
        if self.vertical {
            (self.line, along)
        } else {
            (along, self.line)
        }
    }

    pub(crate) fn len(&self) -> u32 {
        span(self.start, self.end)
    }
}

/// Number of cells from `lo` to `hi` inclusive; 0 when `hi` comes before `lo`.
pub(crate) fn span(lo: u32, hi: u32) -> u32 {
    hi.checked_sub(lo).map_or(0, |d| d.saturating_add(1))
}

type KeyMap = HashMap<Key, u32, BuildHasherDefault<FastHasher>>;

/// Key -> 1-based offset of its first occurrence along the key line.
#[derive(Debug, Default)]
pub(crate) struct LookupIndex {
    first: KeyMap,
}

impl LookupIndex {
    /// Indexes the cells of `key`'s line; `read` yields the key of the cell at
    /// a sheet position (`None` = not indexable).
    pub(crate) fn build(key: &IndexKey, mut read: impl FnMut(u32, u32) -> Option<Key>) -> Self {
        let mut first = KeyMap::default();
        for offset in 1..=key.len() {
            let (col, row) = key.pos(offset);
            if let Some(k) = read(col, row) {
                first.entry(k).or_insert(offset);
            }
        }
        Self { first }
    }

    pub(crate) fn find(&self, k: &Key) -> Option<u32> {
        self.first.get(k).copied()
    }
}

/// Indexes shared between evaluators. Each slot is a `OnceLock`, so concurrent
/// first users build an index exactly once; the map lock is only held to look
/// up or insert the slot, never while building.
#[derive(Default)]
pub(crate) struct LookupCaches {
    slots: RwLock<HashMap<IndexKey, Arc<OnceLock<Arc<LookupIndex>>>>>,
    builds: AtomicUsize,
}

impl LookupCaches {
    pub(crate) fn get_or_build(
        &self,
        key: IndexKey,
        build: impl FnOnce() -> LookupIndex,
    ) -> Arc<LookupIndex> {
        let existing = self
            .slots
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned();
        let slot = existing.unwrap_or_else(|| {
            self.slots
                .write()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(key)
                .or_default()
                .clone()
        });
        slot.get_or_init(|| {
            self.builds.fetch_add(1, Ordering::Relaxed);
            Arc::new(build())
        })
        .clone()
    }

    pub(crate) fn builds(&self) -> usize {
        self.builds.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::span;

    #[test]
    fn span_counts_inclusive_and_clamps_reversed() {
        assert_eq!(span(3, 5), 3);
        assert_eq!(span(5, 3), 0);
        assert_eq!(span(7, 7), 1);
        assert_eq!(span(0, u32::MAX), u32::MAX);
    }
}
