//! Range access: bounds, readiness (which formula cells must run first) and
//! reading.
//!
//! [`RangeView`] gives random
//! access to a resolved rectangle without materialising it. The evaluator
//! guarantees that every formula cell inside a range operand is computed
//! before the function is called, found through the per-sheet formula index
//! in `O(columns * log n + formula cells in range)` -- constants cost nothing.
//! Cells are then read by position (`RangeView::get`). A future lazy variant
//! (evaluating cells of a range only when read) would make the function
//! return a suspension `Step::Need(cell)` instead of a value; the work-stack
//! scheme in `force` already supports that.

use super::{CYCLE, Evaluator, Peek};
use crate::compile::{Rect, Whole};
use crate::index::{IndexKey, Key, LookupIndex, span};
use crate::model::{SheetId, Slot};
use crate::value::Value;
use std::sync::Arc;

/// A resolved, normalised rectangle on one sheet with 1-based relative access.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RangeView {
    pub sheet: SheetId,
    pub c1: u32,
    pub r1: u32,
    pub c2: u32,
    pub r2: u32,
}

impl RangeView {
    /// View over a resolved rectangle (see `Evaluator::resolve`).
    #[must_use]
    pub(crate) fn new(r: &Rect) -> Self {
        Self {
            sheet: r.sheet,
            c1: r.c1,
            r1: r.r1,
            c2: r.c2,
            r2: r.r2,
        }
    }

    #[must_use]
    pub(crate) fn width(&self) -> u32 {
        span(self.c1, self.c2)
    }

    #[must_use]
    pub(crate) fn height(&self) -> u32 {
        span(self.r1, self.r2)
    }

    /// Value at 1-based (`col`, `row`) offsets inside the view; `#REF!`
    /// outside it. Formula cells must already be computed (the evaluator does
    /// that before calling a function); a cell in a cycle reads as `#REF!`.
    #[must_use]
    pub(crate) fn get_ref<'a>(&self, ev: &'a Evaluator<'_>, col: u32, row: u32) -> &'a Value {
        if col == 0 || row == 0 || col > self.width() || row > self.height() {
            return &CYCLE;
        }
        ev.cell_ref(self.sheet, self.c1 + col - 1, self.r1 + row - 1)
    }
}

impl Evaluator<'_> {
    /// Bounds a whole-column / whole-row range by the sheet's used range
    /// (extended by overrides beyond it). `whole` is kept so a function can
    /// still tell the declared shape (full axis) from the present cells.
    pub(crate) fn resolve(&self, r: Rect) -> Rect {
        let (mut uc, mut ur) = self.model.used_range(r.sheet);
        if let Some(&(oc, or)) = self.override_extent.get(&r.sheet) {
            uc = uc.max(oc);
            ur = ur.max(or);
        }
        match r.whole {
            Whole::No => r,
            Whole::Columns => Rect {
                r2: r.r2.min(ur),
                ..r
            },
            Whole::Rows => Rect {
                c2: r.c2.min(uc),
                ..r
            },
        }
    }

    /// Value of a cell as seen by a function reading a range operand.
    pub(crate) fn cell_ref(&self, sheet: SheetId, col: u32, row: u32) -> &Value {
        match self.peek(sheet, col, row) {
            Peek::Ready(v) => v,
            Peek::Cycle(_) | Peek::Pending(_) => &CYCLE,
        }
    }

    /// Index of the key line of `table` (first column if `vertical`, else
    /// first row). Over a table without formula cells, and when no override
    /// lies inside it, the index is shared through the model; otherwise it is
    /// built from this evaluator's (already computed) values and kept here.
    pub(crate) fn lookup_index(&self, table: &RangeView, vertical: bool) -> Arc<LookupIndex> {
        let key = IndexKey {
            sheet: table.sheet,
            vertical,
            line: if vertical { table.c1 } else { table.r1 },
            start: if vertical { table.r1 } else { table.c1 },
            end: if vertical { table.r2 } else { table.c2 },
        };
        let far = if vertical { table.c2 } else { table.r2 };
        if let Some(i) = self.local_indexes.borrow().get(&(key, far)) {
            return Arc::clone(i);
        }
        let idx = if self.is_shareable(table) {
            self.model.lookup_caches.get_or_build(key, || {
                LookupIndex::build(&key, |c, r| match self.model.slot(key.sheet, c, r) {
                    Some(Slot::Const(v)) => Key::of(v),
                    _ => None,
                })
            })
        } else {
            Arc::new(LookupIndex::build(&key, |c, r| {
                Key::of(self.cell_ref(key.sheet, c, r))
            }))
        };
        self.local_indexes
            .borrow_mut()
            .insert((key, far), Arc::clone(&idx));
        idx
    }

    /// Constants only and untouched by this evaluator's overrides.
    fn is_shareable(&self, t: &RangeView) -> bool {
        let inside = |c: u32, r: u32| (t.c1..=t.c2).contains(&c) && (t.r1..=t.r2).contains(&r);
        if self
            .overrides
            .keys()
            .any(|&(s, c, r)| s == t.sheet && inside(c, r))
        {
            return false;
        }
        let Some(sheet) = self.model.sheets.get(t.sheet.index()) else {
            return true;
        };
        !sheet.formula_index.range(t.c1..=t.c2).any(|(_, rows)| {
            let lo = rows.partition_point(|&x| x < t.r1);
            rows.get(lo).is_some_and(|&x| x <= t.r2)
        })
    }

    /// Formula cells inside `r` that still have to run (`.0`), those found in
    /// progress, i.e. cycles (`.1`), and the number of formula positions
    /// inspected (`.2`). Only formula cells are visited.
    pub(super) fn pending_in(&self, r: &Rect) -> (Vec<u32>, Vec<u32>, usize) {
        let (mut pending, mut cycles, mut seen) = (Vec::new(), Vec::new(), 0);
        if r.c2 < r.c1 || r.r2 < r.r1 {
            return (pending, cycles, seen);
        }
        let Some(sheet) = self.model.sheets.get(r.sheet.index()) else {
            return (pending, cycles, seen);
        };
        let cells = sheet
            .formula_index
            .range(r.c1..=r.c2)
            .flat_map(|(&col, rows)| {
                let lo = rows.partition_point(|&x| x < r.r1);
                rows[lo..]
                    .iter()
                    .take_while(|&&x| x <= r.r2)
                    .map(move |&row| (col, row))
            });
        for (col, row) in cells {
            seen += 1;
            match self.peek(r.sheet, col, row) {
                Peek::Pending(g) => pending.push(g),
                Peek::Cycle(g) => cycles.push(g),
                Peek::Ready(_) => {}
            }
        }
        pending.reverse();
        (pending, cycles, seen)
    }

    /// Visits positions of a resolved rectangle in row-major order.
    fn for_each_pos(&self, r: &Rect, f: &mut dyn FnMut(u32, u32) -> bool) {
        if r.c2 < r.c1 || r.r2 < r.r1 {
            return;
        }
        let area = u64::from(r.c2 - r.c1 + 1) * u64::from(r.r2 - r.r1 + 1);
        let n = self
            .model
            .sheets
            .get(r.sheet.index())
            .map_or(0, |s| s.cells.len());
        if area <= 4 * (n as u64 + self.overrides.len() as u64) + 64 {
            (r.r1..=r.r2)
                .flat_map(|row| (r.c1..=r.c2).map(move |col| (col, row)))
                .all(|(col, row)| f(col, row));
            return;
        }
        let inside = |c: u32, rw: u32| (r.c1..=r.c2).contains(&c) && (r.r1..=r.r2).contains(&rw);
        let mut pos: Vec<(u32, u32)> = self
            .model
            .sheets
            .get(r.sheet.index())
            .into_iter()
            .flat_map(|s| s.cells.keys().copied())
            .map(unpack_key)
            .filter(|&(c, rw)| inside(c, rw))
            .map(|(c, rw)| (rw, c))
            .collect();
        pos.extend(
            self.overrides
                .keys()
                .filter(|&&(s, c, rw)| s == r.sheet && inside(c, rw))
                .map(|&(_, c, rw)| (rw, c)),
        );
        pos.sort_unstable();
        pos.dedup();
        for (rw, c) in pos {
            if !f(c, rw) {
                return;
            }
        }
    }

    /// Visits the non-empty cells of a resolved range in row-major order until
    /// `f` returns `false`. All formula cells in the range must be computed
    /// (the evaluator guarantees this before a function runs).
    pub(crate) fn visit_range(&self, r: &Rect, mut f: impl FnMut(u32, u32, &Value) -> bool) {
        self.for_each_pos(r, &mut |col, row| match self.peek(r.sheet, col, row) {
            Peek::Ready(Value::Empty) | Peek::Pending(_) => true,
            Peek::Ready(v) => f(col, row, v),
            Peek::Cycle(_) => f(col, row, &CYCLE),
        });
    }
}

/// Splits a cell key packed as `col << 32 | row` into `(col, row)`.
#[allow(clippy::cast_possible_truncation)] // why: both halves are u32 by construction
fn unpack_key(k: u64) -> (u32, u32) {
    ((k >> 32) as u32, k as u32)
}
