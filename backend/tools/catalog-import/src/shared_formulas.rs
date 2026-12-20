//! Shared formulas (`<f t="shared" si="..">`): a child's formula is its
//! master's text with the relative references shifted by the child's offset
//! from the master (`xlcalc::translate`).

use std::collections::HashMap;

use xlcalc::addr::col_to_index;

use crate::xlsx::{Cell, SharedFormula};

#[derive(Debug, thiserror::Error)]
pub enum SharedError {
    #[error("shared formula group {si} has no master before this cell")]
    MasterMissing { si: String },
    #[error("shared formula child lies outside the group range")]
    OutsideRange,
    #[error("`{0}` is not a valid column")]
    BadColumn(String),
}

/// Positions of the masters of one sheet; masters precede their children in
/// document order, which the reader relies on to hand the master text to the
/// children.
#[derive(Debug)]
struct Master {
    col: i64,
    row: i64,
    /// `(first col, first row, last col, last row)` of the group `ref`.
    range: Option<(i64, i64, i64, i64)>,
}

fn parse_range(range: &str) -> Option<(i64, i64, i64, i64)> {
    let (a, b) = range.split_once(':').unwrap_or((range, range));
    let (c1, r1) = xlcalc::addr::parse_a1(a)?;
    let (c2, r2) = xlcalc::addr::parse_a1(b)?;
    Some((
        i64::from(c1.min(c2)),
        i64::from(r1.min(r2)),
        i64::from(c1.max(c2)),
        i64::from(r1.max(r2)),
    ))
}

/// The text of each shared-formula master of a sheet, to hand to its children.
/// The one place that knows a child's formula is its master's text.
#[derive(Debug, Default)]
pub(crate) struct MasterTexts(HashMap<String, String>);

impl MasterTexts {
    /// `own` for a master (remembered); the master's text for a child, empty
    /// if its master was not seen.
    pub(crate) fn resolve(&mut self, si: &str, own: &str) -> String {
        if own.is_empty() {
            return self.0.get(si).cloned().unwrap_or_default();
        }
        self.0.insert(si.to_owned(), own.to_owned());
        own.to_owned()
    }
}

fn column_index(name: &str) -> Result<i64, SharedError> {
    col_to_index(name)
        .map(i64::from)
        .ok_or_else(|| SharedError::BadColumn(name.to_owned()))
}

#[derive(Debug, Default)]
pub struct Masters {
    pos: HashMap<String, Master>,
}

impl Masters {
    /// The formula text a cell must be built from and the offset
    /// `(d_col, d_row)` to translate it by: `(own text, 0, 0)` for a plain
    /// formula or a master, `(master text, dc, dr)` for a child. `None` for a
    /// cell without a formula. Call it for every cell in document order.
    ///
    /// # Errors
    /// A child whose master was not seen.
    pub fn source<'c>(
        &mut self,
        cell: &'c Cell,
    ) -> Result<Option<(&'c str, i64, i64)>, SharedError> {
        self.source_at(
            (&cell.col, cell.row),
            cell.formula.as_deref(),
            cell.shared.as_ref(),
        )
    }

    /// [`Masters::source`] for a cell at (`col` letters, row) that is not a
    /// [`Cell`], with the formula text it was given (a child's is its master's).
    ///
    /// # Errors
    /// A child whose master was not seen.
    pub(crate) fn source_at<'c>(
        &mut self,
        (col_name, row): (&str, u32),
        formula: Option<&'c str>,
        shared: Option<&SharedFormula>,
    ) -> Result<Option<(&'c str, i64, i64)>, SharedError> {
        let Some(shared) = shared else {
            return Ok(formula.map(|f| (f, 0, 0)));
        };
        if shared.master {
            self.add_master(shared, (col_name, row))?;
            return Ok(formula.map(|f| (f, 0, 0)));
        }
        self.child_source(shared, (col_name, row), formula)
    }

    fn add_master(
        &mut self,
        shared: &SharedFormula,
        (col_name, row): (&str, u32),
    ) -> Result<(), SharedError> {
        self.pos.insert(
            shared.si.clone(),
            Master {
                col: column_index(col_name)?,
                row: i64::from(row),
                range: shared.range.as_deref().and_then(parse_range),
            },
        );
        Ok(())
    }

    /// The master's `formula` and the offset of the child at (`col_name`, `row`) from it.
    fn child_source<'c>(
        &self,
        shared: &SharedFormula,
        (col_name, row): (&str, u32),
        formula: Option<&'c str>,
    ) -> Result<Option<(&'c str, i64, i64)>, SharedError> {
        let missing = || SharedError::MasterMissing {
            si: shared.si.clone(),
        };
        let m = self.pos.get(&shared.si).ok_or_else(missing)?;
        let text = formula.ok_or_else(missing)?;
        let (c, r) = (column_index(col_name)?, i64::from(row));
        if let Some((c1, r1, c2, r2)) = m.range
            && !((c1..=c2).contains(&c) && (r1..=r2).contains(&r))
        {
            return Err(SharedError::OutsideRange);
        }
        Ok(Some((text, c - m.col, r - m.row)))
    }
}
