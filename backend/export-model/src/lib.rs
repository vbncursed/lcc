//! Data types of the Excel export template, shared by the importer (which
//! builds and stores them) and `calc` (which loads and uses them): the
//! sanitised package parts, the cell manifest and the text scrub rules. Serde
//! types and plain functions only, no XML code.

use std::borrow::Cow;
use std::collections::BTreeMap;

mod manifest;
pub mod number_format;
pub mod p75_hint;
mod scrub;
pub mod tables;

pub use manifest::{
    CellClass, DeletedRows, DeletedRowsError, Manifest, ManifestCell, ManifestSheet, ValueType,
    shift_end, shift_start, source_row, template_row,
};
pub use scrub::ScrubRules;

/// The sanitised package and its cell manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportTemplate {
    /// Package path -> bytes, already sanitised.
    pub parts: BTreeMap<String, Vec<u8>>,
    pub manifest: Manifest,
    /// What the exporter must run over every text it writes.
    pub scrub: ScrubRules,
}

impl ExportTemplate {
    /// `text` cleaned by the rules of this template; the exporter applies it
    /// to every text value it writes.
    #[must_use]
    pub fn scrub_text<'t>(&self, text: &'t str) -> Cow<'t, str> {
        self.scrub.scrub_text(text)
    }
}
