//! Rectangular operands of `SUMIF(S)` / `SUMPRODUCT`: a range, or a scalar
//! seen as a 1x1 array.

use crate::addr::{MAX_COL, MAX_ROW};
use crate::compile::{Rect, Whole};
use crate::eval::{Evaluator, Item};
use crate::value::Value;

static EMPTY_VALUE: Value = Value::Empty;

pub(crate) struct Grid {
    rect: Option<Rect>,
    scalar: Value,
    /// Cells actually present (whole columns/rows are bounded by the used
    /// range); everything beyond reads as empty.
    pub w: u32,
    pub h: u32,
    /// Declared shape: a whole column/row spans the full sheet axis.
    logical: (u64, u64),
}

impl Grid {
    pub(crate) fn new(item: &Item) -> Self {
        match item {
            Item::V(v) => Self {
                rect: None,
                scalar: v.clone(),
                w: 1,
                h: 1,
                logical: (1, 1),
            },
            Item::Range(raw) => {
                let r = *raw; // already bounded when it was loaded
                let span = |a: u32, b: u32| if b >= a { b - a + 1 } else { 0 };
                Self {
                    rect: Some(r),
                    scalar: Value::Empty,
                    w: span(r.c1, r.c2),
                    h: span(r.r1, r.r2),
                    logical: match r.whole {
                        Whole::No => (u64::from(span(r.c1, r.c2)), u64::from(span(r.r1, r.r2))),
                        Whole::Columns => {
                            (u64::from(span(r.c1, r.c2)), u64::from(span(r.r1, MAX_ROW)))
                        }
                        Whole::Rows => {
                            (u64::from(span(r.c1, MAX_COL)), u64::from(span(r.r1, r.r2)))
                        }
                    },
                }
            }
        }
    }

    pub(crate) fn same_shape(&self, other: &Self) -> bool {
        self.logical == other.logical
    }

    /// The same top-left cell, but `like`'s present size (a scalar stays 1x1).
    pub(crate) fn resized_to(mut self, like: &Self) -> Self {
        if let Some(r) = &mut self.rect {
            r.c2 = (r.c1 + like.w.max(1) - 1).min(MAX_COL);
            r.r2 = (r.r1 + like.h.max(1) - 1).min(MAX_ROW);
            r.whole = Whole::No;
            self.w = r.c2 - r.c1 + 1;
            self.h = r.r2 - r.r1 + 1;
        }
        self
    }

    /// Cell at 0-based (`i` column, `j` row) offsets; empty outside the
    /// present area.
    pub(crate) fn get<'a>(&'a self, ev: &'a Evaluator<'_>, i: u32, j: u32) -> &'a Value {
        match &self.rect {
            None if i == 0 && j == 0 => &self.scalar,
            Some(r) if i < self.w && j < self.h => ev.cell_ref(r.sheet, r.c1 + i, r.r1 + j),
            _ => &EMPTY_VALUE,
        }
    }
}
