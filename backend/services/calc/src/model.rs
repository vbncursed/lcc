//! The workbook model of one catalog version: loading, binding of form
//! fields to cells and calculation.

mod binding;
mod build;
mod calc;

use std::collections::BTreeMap;
use std::sync::Arc;

use export_model::ExportTemplate;

use xlcalc::{Model, SheetId};

pub use crate::error::CalcFailure;
pub use calc::{FieldState, FieldValue, Outcome, Variant};

use binding::{Binding, ResultRow};

/// Name of the sheet that holds the form cells and the result block.
pub const MAIN_SHEET: &str = "2. Модель";
/// Service table: form field -> cells.
pub const BINDING_TABLE: &str = "__binding";
/// Service table: result key -> cells of the two variants.
pub const RESULTS_TABLE: &str = "__results";
pub use export_model::tables::{
    CELLS_TABLE as EXPORT_CELLS_TABLE, TEMPLATE_TABLE as EXPORT_TEMPLATE_TABLE,
};

/// Immutable, shareable model: compiled formulas plus the binding tables.
pub struct CalcModel {
    model: Model,
    main: SheetId,
    bindings: BTreeMap<String, Binding>,
    results: Vec<ResultRow>,
    /// The sanitised export template; `None` for a catalog version without
    /// the export tables. Decoded once, shared by every request.
    template: Option<Arc<ExportTemplate>>,
}

impl CalcModel {
    /// The export template of this catalog version, if it has one.
    #[must_use]
    pub fn export_template(&self) -> Option<&ExportTemplate> {
        self.template.as_deref()
    }

    /// The main sheet and the formula model, for the exporter.
    pub(crate) fn parts(&self) -> (&Model, SheetId) {
        (&self.model, self.main)
    }

    /// The underlying formula model. Test support, not part of the stable API.
    #[doc(hidden)]
    #[must_use]
    pub fn xl_model(&self) -> &Model {
        &self.model
    }
}
