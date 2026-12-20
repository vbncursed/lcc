//! Imports the source Excel workbook as a new immutable catalog version.

use std::collections::BTreeMap;
use std::path::Path;

use catalog::store::Store;
use serde_json::Value;

pub mod binding;
pub mod cli;
pub mod error;
pub mod export_tables;
pub mod export_template;
pub mod form_schema;
pub mod matrix;
pub mod model;
mod names;
pub mod report;
pub mod shared_formulas;
mod styles;
pub mod xlsx;

use error::ImportError;
use report::Report;

/// Reads `path`, applies catalog migrations and writes a new version.
/// Returns the version id and the import report.
///
/// # Errors
/// Fails on an unreadable workbook or a database error.
pub async fn import(
    store: &Store,
    path: &Path,
    source: &str,
    activate: bool,
) -> Result<(i64, Report), ImportError> {
    let path = path.to_owned();
    let (schema, tables, report) =
        tokio::task::spawn_blocking(move || read_stable(&path, || read_workbook(&path))).await??;
    store.migrate().await?;
    let id = store
        .create_version(source, schema, tables, activate)
        .await?;
    Ok((id, report))
}

/// Form schema, catalog tables and import report.
type WorkbookData = (Value, BTreeMap<String, Vec<Value>>, Report);

/// The form schema, the catalog tables and the report of the workbook at `path`.
fn read_workbook(path: &Path) -> Result<WorkbookData, ImportError> {
    let wb = xlsx::open(path)?;
    let mut report = Report::default();
    let (schema, bindings) = form_schema::extract_with_bindings(&wb, &mut report)?;
    let mut tables = model::extract(&wb, &mut report)?;
    tables.extend(binding::tables(&bindings));
    let (template, notes) =
        export_template::build_export_template_with_notes(path, &export_tables::EXPORT_SHEETS)?;
    report.notes.extend(notes);
    tables.extend(export_tables::tables(&template));
    Ok((schema, tables, report))
}

/// Runs `read`, which opens the workbook several times, and fails if the file
/// changed (size or modification time) in the meantime.
fn read_stable<T>(
    path: &Path,
    read: impl FnOnce() -> Result<T, ImportError>,
) -> Result<T, ImportError> {
    let stamp = || -> std::io::Result<_> {
        let m = std::fs::metadata(path)?;
        Ok((m.len(), m.modified()?))
    };
    let before = stamp()?;
    let out = read()?;
    if stamp()? == before {
        Ok(out)
    } else {
        Err(ImportError::WorkbookChanged)
    }
}

/// Parses the PAT matrix workbook and replaces the stored matrix wholesale.
///
/// # Errors
/// Fails on an unreadable or malformed workbook or a database error.
pub async fn import_matrix(
    store: &Store,
    path: &Path,
    source: &str,
) -> Result<Report, ImportError> {
    let path = path.to_owned();
    let (data, notes) =
        tokio::task::spawn_blocking(move || matrix::parse_with_notes(&path)).await??;
    store.migrate().await?;
    store.replace_matrix(source, data).await?;
    Ok(Report {
        notes,
        ..Report::default()
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // why: test code

    use super::*;

    #[test]
    fn a_file_that_changes_during_the_read_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("w.xlsx");
        std::fs::write(&file, "a").unwrap();
        assert_eq!(read_stable(&file, || Ok(1)).unwrap(), 1);
        let r = read_stable(&file, || {
            std::fs::write(&file, "longer").unwrap();
            Ok(1)
        });
        assert!(matches!(r, Err(ImportError::WorkbookChanged)));
    }
}
