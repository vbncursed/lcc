//! Workbook model: sheets, constants and compiled formulas.
//!
//! A [`Model`] is immutable after [`ModelBuilder::build`], hence `Send + Sync`
//! and shareable between evaluations; all per-evaluation state lives in
//! [`crate::Evaluator`].

use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

use thiserror::Error;

use crate::addr::index_to_col;
use crate::compile::{Compiled, Op, compile};
use crate::error::ParseError;
use crate::index::LookupCaches;
use crate::parse::parse;
use crate::value::Value;

/// Handle of a sheet inside one model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SheetId(u32);

impl SheetId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Failure to assemble a model.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ModelError {
    /// A formula refers to a sheet that does not exist.
    #[error("formula on sheet {from_sheet:?} refers to unknown sheet {name:?}")]
    UnknownSheet { from_sheet: String, name: String },
    /// `VLOOKUP`/`HLOOKUP` with a literal 4th argument other than `0`/`FALSE`
    /// (approximate match is not supported) or without one.
    #[error("{sheet}!{cell}: only exact-match lookups (4th argument 0 or FALSE) are supported")]
    UnsupportedLookupMode { sheet: String, cell: String },
    /// A cell was added with a [`SheetId`] that belongs to another builder.
    #[error("cell {cell} was added to sheet id {sheet}, which this builder does not have")]
    ForeignSheet { sheet: u32, cell: String },
}

/// Cheap multiplicative hasher for packed `(col, row)` keys.
#[derive(Default)]
pub(crate) struct FastHasher(u64);

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        // Multiplication leaves the entropy in the high bits, but hash tables
        // pick buckets from the low ones (f64 bit patterns of integers have
        // all-zero low bits): fold the high half down.
        self.0 ^ (self.0 >> 32)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

pub(crate) type CellMap = HashMap<u64, Slot, BuildHasherDefault<FastHasher>>;

pub(crate) fn key(col: u32, row: u32) -> u64 {
    (u64::from(col) << 32) | u64::from(row)
}

pub(crate) enum Slot {
    Const(Value),
    /// Index into [`Model::formulas`].
    Formula(u32),
}

pub(crate) struct FormulaCell {
    pub sheet: SheetId,
    pub col: u32,
    pub row: u32,
    pub ops: Box<[Op]>,
    pub cached: Option<Value>,
}

pub(crate) struct SheetData {
    pub name: String,
    pub cells: CellMap,
    /// Formula cells only: column -> ascending rows. Lets range readiness
    /// checks skip constants (a 56k x 15 constant table costs O(columns)).
    pub formula_index: BTreeMap<u32, Vec<u32>>,
    /// (max column, max row) over constants and formulas.
    pub used: (u32, u32),
}

pub struct Model {
    pub(crate) sheets: Vec<SheetData>,
    by_name: HashMap<String, SheetId>,
    pub(crate) formulas: Vec<FormulaCell>,
    pub(crate) lookup_caches: LookupCaches,
}

/// Sheet names are case-insensitive: the key two names share iff they name
/// the same sheet.
pub(crate) fn sheet_key(name: &str) -> String {
    name.to_lowercase()
}

impl Model {
    #[must_use]
    pub fn sheet_id(&self, name: &str) -> Option<SheetId> {
        self.by_name.get(&sheet_key(name)).copied()
    }

    /// Excel's stored value of a formula cell (if any), or a constant's value.
    #[must_use]
    pub fn cached(&self, sheet: SheetId, col: u32, row: u32) -> Option<&Value> {
        match self.slot(sheet, col, row)? {
            Slot::Const(v) => Some(v),
            Slot::Formula(f) => self.formulas.get(*f as usize)?.cached.as_ref(),
        }
    }

    /// Test counter: shared lookup indexes built so far.
    #[doc(hidden)]
    #[must_use]
    pub fn shared_index_builds(&self) -> usize {
        self.lookup_caches.builds()
    }

    pub fn formula_cells(&self) -> impl Iterator<Item = (SheetId, u32, u32)> + '_ {
        self.formulas.iter().map(|f| (f.sheet, f.col, f.row))
    }

    /// (max column, max row) over constants and formulas; `(0, 0)` if empty.
    #[must_use]
    pub fn used_range(&self, sheet: SheetId) -> (u32, u32) {
        self.sheets.get(sheet.index()).map_or((0, 0), |s| s.used)
    }

    #[must_use]
    pub fn sheet_name(&self, sheet: SheetId) -> Option<&str> {
        self.sheets.get(sheet.index()).map(|s| s.name.as_str())
    }

    pub(crate) fn slot(&self, sheet: SheetId, col: u32, row: u32) -> Option<&Slot> {
        self.sheets.get(sheet.index())?.cells.get(&key(col, row))
    }
}

enum Entry {
    Const(Value),
    Formula {
        compiled: Compiled,
        cached: Option<Value>,
    },
}

/// Collects constants and formulas, then freezes them into a [`Model`].
#[derive(Default)]
pub struct ModelBuilder {
    names: Vec<String>,
    by_name: HashMap<String, SheetId>,
    /// Ordered by (sheet, row, column) so that builds are deterministic.
    cells: BTreeMap<(u32, u32, u32), Entry>,
}

impl ModelBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a sheet; an existing sheet of the same (case-insensitive) name is
    /// returned instead of creating a duplicate.
    pub fn add_sheet(&mut self, name: &str) -> SheetId {
        let lower = sheet_key(name);
        if let Some(id) = self.by_name.get(&lower) {
            return *id;
        }
        let id = SheetId(u32::try_from(self.names.len()).unwrap_or(u32::MAX));
        self.names.push(name.to_string());
        self.by_name.insert(lower, id);
        id
    }

    // why: public builder API with ~60 call sites; (sheet, col, row, value) is the natural shape

    #[allow(clippy::too_many_arguments)]
    pub fn set_constant(&mut self, sheet: SheetId, col: u32, row: u32, value: Value) {
        let k = (sheet.0, row, col);
        if value == Value::Empty {
            self.cells.remove(&k);
        } else {
            self.cells.insert(k, Entry::Const(value));
        }
    }

    /// Parses and compiles `formula` (without or with a leading `=`).
    ///
    /// # Errors
    /// The parser's error for malformed text or an unsupported function; a
    /// wrong argument count is a syntax error.
    // why: public builder API with ~60 call sites; (sheet, col, row, ...) is the natural shape
    #[allow(clippy::too_many_arguments)]
    pub fn set_formula(
        &mut self,
        sheet: SheetId,
        col: u32,
        row: u32,
        formula: &str,
        cached: Option<Value>,
    ) -> Result<(), ParseError> {
        let expr = parse(formula)?;
        let by_name = &self.by_name;
        let compiled = compile(&expr, sheet, &|n| by_name.get(&sheet_key(n)).copied())?;
        drop(expr);
        self.cells
            .insert((sheet.0, row, col), Entry::Formula { compiled, cached });
        Ok(())
    }

    /// Points the sheet references of `compiled` (in sheet `s`, at `(col, row)`) at their sheets.
    fn link(
        &self,
        compiled: &mut Compiled,
        s: u32,
        (col, row): (u32, u32),
    ) -> Result<(), ModelError> {
        let own_name = || self.names.get(s as usize).cloned().unwrap_or_default();
        for (op, name) in std::mem::take(&mut compiled.unresolved) {
            let id =
                self.by_name
                    .get(&sheet_key(&name))
                    .ok_or_else(|| ModelError::UnknownSheet {
                        from_sheet: own_name(),
                        name,
                    })?;
            compiled.patch_sheet(op, *id);
        }
        if compiled.bad_lookup {
            return Err(ModelError::UnsupportedLookupMode {
                sheet: own_name(),
                cell: format!("{}{row}", index_to_col(col)),
            });
        }
        Ok(())
    }

    /// Freezes the model.
    ///
    /// # Errors
    /// [`ModelError::UnknownSheet`] if a reference names a missing sheet;
    /// [`ModelError::ForeignSheet`] if a cell was added with a [`SheetId`] of
    /// another builder.
    pub fn build(mut self) -> Result<Model, ModelError> {
        let mut sheets: Vec<SheetData> = self
            .names
            .iter()
            .map(|n| SheetData {
                name: n.clone(),
                cells: CellMap::default(),
                formula_index: BTreeMap::new(),
                used: (0, 0),
            })
            .collect();
        let mut formulas = Vec::new();
        for ((s, row, col), entry) in std::mem::take(&mut self.cells) {
            // A foreign SheetId (from another builder) has no sheet here.
            if s as usize >= sheets.len() {
                return Err(ModelError::ForeignSheet {
                    sheet: s,
                    cell: format!("{}{row}", index_to_col(col)),
                });
            }
            let sheet = SheetId(s);
            let is_formula = matches!(entry, Entry::Formula { .. });
            let slot = match entry {
                Entry::Const(v) => Slot::Const(v),
                Entry::Formula {
                    mut compiled,
                    cached,
                } => {
                    self.link(&mut compiled, s, (col, row))?;
                    formulas.push(FormulaCell {
                        sheet,
                        col,
                        row,
                        ops: compiled.ops.into_boxed_slice(),
                        cached,
                    });
                    Slot::Formula(u32::try_from(formulas.len() - 1).unwrap_or(u32::MAX))
                }
            };
            let data = &mut sheets[s as usize];
            if is_formula {
                data.formula_index.entry(col).or_default().push(row);
            }
            data.used = (data.used.0.max(col), data.used.1.max(row));
            data.cells.insert(key(col, row), slot);
        }
        Ok(Model {
            sheets,
            by_name: self.by_name,
            formulas,
            lookup_caches: LookupCaches::default(),
        })
    }
}
