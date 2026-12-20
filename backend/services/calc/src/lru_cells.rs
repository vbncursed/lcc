//! Bounded LRU of single-flight cells keyed by catalog version.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use tokio::sync::OnceCell;

/// A per-version slot: concurrent initialisers share one run.
pub(crate) type Cell<T> = Arc<OnceCell<T>>;

struct Entries<T> {
    map: HashMap<i64, (Cell<T>, u64)>,
    tick: u64,
}

pub(crate) struct Cells<T> {
    capacity: usize,
    entries: Mutex<Entries<T>>,
}

impl<T> Cells<T> {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Mutex::new(Entries {
                map: HashMap::new(),
                tick: 0,
            }),
        }
    }

    /// Returns the cell of `version`, creating it and evicting the least
    /// recently used entry when over the bound.
    pub(crate) fn cell(&self, version: i64) -> Cell<T> {
        let mut guard = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let entries = &mut *guard;
        entries.tick += 1;
        let tick = entries.tick;
        let cell = {
            let slot = entries
                .map
                .entry(version)
                .or_insert_with(|| (Cell::default(), tick));
            slot.1 = tick;
            slot.0.clone()
        };
        while entries.map.len() > self.capacity {
            let Some(oldest) = entries
                .map
                .iter()
                .filter(|(v, _)| **v != version)
                .min_by_key(|(_, (_, used))| *used)
                .map(|(v, _)| *v)
            else {
                break;
            };
            entries.map.remove(&oldest);
        }
        cell
    }

    /// Drops the placeholder of a failed run so it does not take a slot.
    pub(crate) fn forget_if_empty(&self, version: i64, cell: &Cell<T>) {
        let mut guard = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((current, _)) = guard.map.get(&version)
            && Arc::ptr_eq(current, cell)
            && !cell.initialized()
        {
            guard.map.remove(&version);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_the_bound_the_least_recently_used_version_goes() {
        // Ties in the use counter would fall to the hash order: repeat so a
        // counter that does not advance cannot pass by luck.
        for _ in 0..32 {
            let cells = Cells::<u8>::new(2);
            let (one, two) = (cells.cell(1), cells.cell(2));
            let _ = cells.cell(1);
            let _ = cells.cell(3);
            assert!(Arc::ptr_eq(&one, &cells.cell(1)), "recently used stays");
            assert!(!Arc::ptr_eq(&two, &cells.cell(2)), "least recent is gone");
        }
    }

    #[test]
    fn a_failed_run_gives_its_slot_back() {
        let cells = Cells::<u8>::new(4);
        let failed = cells.cell(7);
        cells.forget_if_empty(7, &failed);
        assert!(
            !Arc::ptr_eq(&failed, &cells.cell(7)),
            "empty slot is dropped"
        );
    }

    #[test]
    fn a_filled_slot_survives_forgetting() {
        let cells = Cells::<u8>::new(4);
        let done = cells.cell(7);
        assert!(done.set(1).is_ok());
        cells.forget_if_empty(7, &done);
        assert!(Arc::ptr_eq(&done, &cells.cell(7)));
    }

    #[test]
    fn forgetting_a_stale_cell_keeps_the_current_one() {
        let cells = Cells::<u8>::new(4);
        let current = cells.cell(7);
        cells.forget_if_empty(7, &Cell::default());
        assert!(Arc::ptr_eq(&current, &cells.cell(7)));
    }
}
