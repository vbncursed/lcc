use crate::xlsx::XlsxError;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error(transparent)]
    Xlsx(#[from] XlsxError),
    #[error(transparent)]
    FormSchema(#[from] crate::form_schema::FormSchemaError),
    #[error(transparent)]
    Model(#[from] crate::model::ModelError),
    #[error(transparent)]
    ExportTemplate(#[from] crate::export_template::ExportTemplateError),
    #[error(transparent)]
    Matrix(#[from] crate::matrix::MatrixError),
    #[error(transparent)]
    Catalog(#[from] catalog::error::CatalogError),
    #[error("reading the workbook: {0}")]
    Io(#[from] std::io::Error),
    #[error("the workbook changed while it was being imported")]
    WorkbookChanged,
    #[error("import task failed: {0}")]
    Task(#[from] tokio::task::JoinError),
}
