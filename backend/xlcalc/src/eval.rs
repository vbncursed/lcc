//! Lazy, memoised evaluation with explicit stacks.
//!
//! `Evaluator::value` runs an iterative depth-first search over the cell
//! dependency graph. Each formula cell is a *frame* `(cell, pc, base)` on a
//! work stack; the operand stack is shared and each frame only touches the
//! part above its `base`. When a frame meets an operand cell (or a range
//! containing cells) that is not computed yet, it records its `pc`, pushes the
//! missing cells as new frames and is resumed later at the same operation. A
//! cell found *in progress* is a cycle: that reference evaluates to `#REF!`
//! and a [`Diagnostic::Cycle`] is recorded. Neither formula length nor
//! dependency depth consumes native stack.
//!
//! Range readiness is checked through a per-sheet index of formula cells
//! only (see `range`), so constant tables are never scanned cell by cell.

mod exec;
mod range;
mod types;

pub(crate) use range::RangeView;
pub use types::{Diagnostic, Overrides};

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::ast::ExcelError;
use crate::compile::Rect;
use crate::index::{IndexKey, LookupIndex};
use crate::model::{Model, Slot};
use crate::value::Value;

use crate::model::SheetId;

static EMPTY: Value = Value::Empty;
static CYCLE: Value = Value::Error(ExcelError::Ref);

/// An operand on the value stack: a scalar or an (unread) range.
pub(crate) enum Item {
    V(Value),
    Range(Rect),
}

enum Memo {
    Todo,
    InProgress,
    Done(Value),
}

enum Peek<'a> {
    Ready(&'a Value),
    Pending(u32),
    Cycle(u32),
}

/// Per-evaluation state over an immutable [`Model`].
pub struct Evaluator<'m> {
    model: &'m Model,
    overrides: HashMap<(SheetId, u32, u32), Value>,
    memo: Vec<Memo>,
    diagnostics: Vec<Diagnostic>,
    evaluated: usize,
    scanned: usize,
    /// Per sheet: furthest (column, row) holding an override, so that
    /// whole-column / whole-row ranges include overrides beyond the used range.
    override_extent: HashMap<SheetId, (u32, u32)>,
    /// Lookup indexes already resolved by this evaluator (shared or own),
    /// keyed by key line and the table's far edge (sharing depends on the
    /// whole table, not on the key line alone).
    local_indexes: RefCell<HashMap<(IndexKey, u32), Arc<LookupIndex>>>,
}

impl Model {
    #[must_use]
    pub fn evaluator(&self, overrides: Overrides) -> Evaluator<'_> {
        let mut override_extent: HashMap<SheetId, (u32, u32)> = HashMap::new();
        for &(sheet, col, row) in overrides.0.keys() {
            let e = override_extent.entry(sheet).or_default();
            *e = (e.0.max(col), e.1.max(row));
        }
        Evaluator {
            model: self,
            overrides: overrides.0,
            override_extent,
            memo: self.formulas.iter().map(|_| Memo::Todo).collect(),
            diagnostics: Vec::new(),
            evaluated: 0,
            scanned: 0,
            local_indexes: RefCell::default(),
        }
    }
}

impl Evaluator<'_> {
    /// Value of a cell (computed on first use, then memoised). A cell without
    /// content is [`Value::Empty`].
    pub fn value(&mut self, sheet: SheetId, col: u32, row: u32) -> Value {
        if let Some(v) = self.overrides.get(&(sheet, col, row)) {
            return v.clone();
        }
        match self.model.slot(sheet, col, row) {
            None => Value::Empty,
            Some(Slot::Const(v)) => v.clone(),
            Some(Slot::Formula(f)) => {
                let f = *f;
                self.force(f);
                match &self.memo[f as usize] {
                    Memo::Done(v) => v.clone(),
                    _ => Value::Error(ExcelError::Ref),
                }
            }
        }
    }

    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Test counter: positions inspected by range readiness checks.
    #[doc(hidden)]
    #[must_use]
    pub fn scanned_positions(&self) -> usize {
        self.scanned
    }

    /// Number of formula cells evaluated so far (each at most once).
    #[must_use]
    pub fn evaluated_cells(&self) -> usize {
        self.evaluated
    }

    /// Formula cells evaluated so far (finished ones), in model order: the
    /// cells a request actually depended on.
    pub fn evaluated_cell_ids(&self) -> impl Iterator<Item = (SheetId, u32, u32)> + '_ {
        self.memo
            .iter()
            .zip(&self.model.formulas)
            .filter(|(m, _)| matches!(m, Memo::Done(_)))
            .map(|(_, c)| (c.sheet, c.col, c.row))
    }

    fn peek(&self, sheet: SheetId, col: u32, row: u32) -> Peek<'_> {
        if !self.overrides.is_empty()
            && let Some(v) = self.overrides.get(&(sheet, col, row))
        {
            return Peek::Ready(v);
        }
        match self.model.slot(sheet, col, row) {
            None => Peek::Ready(&EMPTY),
            Some(Slot::Const(v)) => Peek::Ready(v),
            Some(Slot::Formula(f)) => match &self.memo[*f as usize] {
                Memo::Todo => Peek::Pending(*f),
                Memo::InProgress => Peek::Cycle(*f),
                Memo::Done(v) => Peek::Ready(v),
            },
        }
    }

    fn note_cycle(&mut self, f: u32) {
        let c = &self.model.formulas[f as usize];
        let d = Diagnostic::Cycle {
            sheet: c.sheet,
            col: c.col,
            row: c.row,
        };
        if !self.diagnostics.contains(&d) {
            self.diagnostics.push(d);
        }
    }

    /// Single-value view of an operand (a 1x1 range is its cell).
    pub(crate) fn scalar(&self, item: &Item) -> Value {
        match item {
            Item::V(v) => v.clone(),
            Item::Range(r) => {
                let r = self.resolve(*r);
                if r.c1 == r.c2 && r.r1 == r.r2 {
                    match self.peek(r.sheet, r.c1, r.r1) {
                        Peek::Ready(v) => v.clone(),
                        Peek::Cycle(_) | Peek::Pending(_) => Value::Error(ExcelError::Ref),
                    }
                } else {
                    Value::Error(ExcelError::Value)
                }
            }
        }
    }
}
