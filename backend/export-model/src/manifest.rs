//! The cell manifest: what every non-empty cell of the three sheets is.

use serde::{Deserialize, Serialize};

/// How a cell of the template is classified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellClass {
    /// A literal value.
    #[serde(rename = "constant")]
    Constant,
    /// Formula (class A): every precedent is on the three sheets. Kept live.
    #[serde(rename = "self_contained")]
    FormulaSelfContained,
    /// Formula (class B): reads at least one removed sheet. Replaced by a value.
    #[serde(rename = "derived")]
    FormulaDerived,
    /// Formula (class C): reads an external workbook (`[n]`). Replaced by a value.
    #[serde(rename = "external")]
    FormulaExternal,
}

/// Type of the value of a cell (the cached one for a formula).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    Number,
    Text,
    Bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestCell {
    /// Address, e.g. `C26`.
    pub addr: String,
    pub class: CellClass,
    /// Formula text of a formula cell: shared formulas unshared, defined
    /// names replaced by cell addresses; no leading `=`.
    pub formula: Option<String>,
    pub value_type: ValueType,
    /// The original has a cached value. When `false` the cell is empty in the
    /// template and the exporter must compute it.
    pub has_cached_value: bool,
    /// The template cell is empty on purpose: the original text named a
    /// removed sheet or was an internal address, or the cell is part of the
    /// cleared contents block. The exporter writes such a cell empty and never
    /// computes it, whatever its class or formula.
    pub blanked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSheet {
    pub name: String,
    /// Path of the sheet part in the template package.
    pub part_path: String,
    /// Cells in document order. Addresses are those of the template.
    pub cells: Vec<ManifestCell>,
    /// Rows of the original sheet (ascending) left out of the template. The
    /// calc model keeps the original addresses, so every row below one of
    /// them sits higher in the template; see [`template_row`].
    #[serde(default, skip_serializing_if = "is_none_deleted")]
    pub deleted_rows: DeletedRows,
}

/// Original rows (1-based) left out of a template: strictly ascending, which
/// [`template_row`] and [`source_row`] rely on. The only way in is
/// [`DeletedRows::new`] (serde goes through it too); it reads as `&[u32]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<u32>", into = "Vec<u32>")]
pub struct DeletedRows(Vec<u32>);

/// The rows given to [`DeletedRows::new`] are not strictly ascending from 1.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("deleted rows must be strictly ascending and start at row 1 or later")]
pub struct DeletedRowsError;

impl DeletedRows {
    /// # Errors
    /// [`DeletedRowsError`] unless the rows are strictly ascending and >= 1.
    pub fn new(rows: Vec<u32>) -> Result<Self, DeletedRowsError> {
        let ok = rows.first().is_none_or(|&r| r >= 1) && rows.windows(2).all(|w| w[0] < w[1]);
        if ok {
            Ok(Self(rows))
        } else {
            Err(DeletedRowsError)
        }
    }

    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}

impl std::ops::Deref for DeletedRows {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        &self.0
    }
}

impl TryFrom<Vec<u32>> for DeletedRows {
    type Error = DeletedRowsError;
    fn try_from(rows: Vec<u32>) -> Result<Self, Self::Error> {
        Self::new(rows)
    }
}

impl From<DeletedRows> for Vec<u32> {
    fn from(d: DeletedRows) -> Self {
        d.0
    }
}

impl<const N: usize> PartialEq<[u32; N]> for DeletedRows {
    fn eq(&self, other: &[u32; N]) -> bool {
        self.0 == other
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub sheets: Vec<ManifestSheet>,
}

/// The template row of the original row `source`; `None` if it was deleted.
/// `deleted` must be ascending without repeats (a [`DeletedRows`] is).
#[must_use]
pub fn template_row(deleted: &[u32], source: u32) -> Option<u32> {
    if deleted.binary_search(&source).is_ok() {
        return None;
    }
    Some(shift_start(deleted, source))
}

/// Where the original row `row` starts as the first row of a range: moved up
/// by the deleted rows above it (a deleted `row` itself makes the range start
/// at the next kept row). `deleted` as for [`template_row`].
#[must_use]
pub fn shift_start(deleted: &[u32], row: u32) -> u32 {
    let before = deleted.partition_point(|&d| d < row);
    row.saturating_sub(u32::try_from(before).unwrap_or(u32::MAX))
}

/// Where the original row `row` ends as the last row of a range: a deleted
/// `row` itself is gone too, so the range ends at the kept row above it.
/// `deleted` as for [`template_row`].
#[must_use]
pub fn shift_end(deleted: &[u32], row: u32) -> u32 {
    let upto = deleted.partition_point(|&d| d <= row);
    row.saturating_sub(u32::try_from(upto).unwrap_or(u32::MAX))
}

/// The original row of the template row `template`; `deleted` as for
/// [`template_row`].
#[must_use]
pub fn source_row(deleted: &[u32], template: u32) -> u32 {
    deleted
        .iter()
        .fold(template, |row, &d| if row >= d { row + 1 } else { row })
}

fn is_none_deleted(d: &DeletedRows) -> bool {
    d.is_empty()
}
