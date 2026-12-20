//! Command line of the `catalog-import` binary.

use std::path::PathBuf;

use anyhow::Context;
use catalog::store::Store;
use clap::Parser;
use sqlx::postgres::PgPoolOptions;

use crate::report::Report;

/// Import the source workbook as a new catalog version.
#[derive(Debug, Parser)]
#[command(name = "catalog-import", version)]
pub struct Cli {
    /// Source `.xlsx` workbook.
    pub file: PathBuf,
    /// Free-text description of the source (stored with the version).
    #[arg(long)]
    pub source: String,
    /// Make the new version the active one.
    #[arg(long)]
    pub activate: bool,
    /// Treat the file as the PAT matrix workbook and replace the stored matrix.
    #[arg(long, conflicts_with = "activate")]
    pub matrix: bool,
}

/// Opens the catalog database named by `url` (the `DATABASE_URL` value).
///
/// # Errors
/// `url` is missing or the database cannot be reached.
pub async fn connect(url: Option<String>) -> anyhow::Result<Store> {
    let url = url.context("DATABASE_URL is not set")?;
    let pool = PgPoolOptions::new()
        .connect(&url)
        .await
        .context("connecting to the database")?;
    Ok(Store::new(pool))
}

/// Runs the import the command line asks for. Returns the line for stdout
/// (the new version id, or a note that the matrix was replaced) and the report
/// for stderr.
///
/// # Errors
/// The import failed; the message names which one.
pub async fn run(cli: &Cli, store: &Store) -> anyhow::Result<(String, Report)> {
    if cli.matrix {
        let report = crate::import_matrix(store, &cli.file, &cli.source)
            .await
            .context("matrix import failed")?;
        return Ok(("matrix replaced".to_owned(), report));
    }
    let (id, report) = crate::import(store, &cli.file, &cli.source, cli.activate)
        .await
        .context("import failed")?;
    Ok((id.to_string(), report))
}

/// The whole command: connect, import, print the report to stderr and the
/// result line to stdout.
///
/// # Errors
/// As [`connect`] and [`run`].
pub async fn execute(cli: &Cli, database_url: Option<String>) -> anyhow::Result<()> {
    let store = connect(database_url).await?;
    let (line, report) = run(cli, &store).await?;
    eprint!("{report}");
    println!("{line}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind;

    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("catalog-import").chain(args.iter().copied()))
    }

    #[test]
    fn file_and_source_are_enough_and_flags_default_off() {
        let c = parse(&["book.xlsx", "--source", "v1"]).expect("must load");
        assert_eq!(c.file, PathBuf::from("book.xlsx"));
        assert_eq!(c.source, "v1");
        assert!(!c.activate && !c.matrix);
    }

    #[test]
    fn flags_are_read() {
        assert!(
            parse(&["b.xlsx", "--source", "s", "--activate"])
                .expect("must load")
                .activate
        );
        assert!(
            parse(&["b.xlsx", "--source", "s", "--matrix"])
                .expect("must load")
                .matrix
        );
    }

    #[test]
    fn matrix_and_activate_exclude_each_other() {
        let e =
            parse(&["b.xlsx", "--source", "s", "--matrix", "--activate"]).expect_err("must fail");
        assert_eq!(e.kind(), ErrorKind::ArgumentConflict);
    }

    #[test]
    fn file_and_source_are_required() {
        let e = parse(&["--source", "s"]).expect_err("must fail");
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
        let e = parse(&["b.xlsx"]).expect_err("must fail");
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
    }
}
