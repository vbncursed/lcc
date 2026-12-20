//! Public evaluation inputs and outputs.

use std::collections::HashMap;

use crate::model::SheetId;
use crate::value::Value;

/// Cell values replacing the model's constants and formulas for one
/// evaluation.
#[derive(Debug, Clone, Default)]
pub struct Overrides(pub(super) HashMap<(SheetId, u32, u32), Value>);

impl Overrides {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, cell: (SheetId, u32, u32), value: Value) -> Option<Value> {
        self.0.insert(cell, value)
    }
}

impl FromIterator<((SheetId, u32, u32), Value)> for Overrides {
    fn from_iter<I: IntoIterator<Item = ((SheetId, u32, u32), Value)>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

/// A problem noticed during evaluation (the cell itself evaluates to an error).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diagnostic {
    /// The formula cell depends on itself.
    Cycle { sheet: SheetId, col: u32, row: u32 },
}
