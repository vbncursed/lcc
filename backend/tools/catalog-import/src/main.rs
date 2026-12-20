use catalog_import::cli::{self, Cli};
use clap::Parser;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::execute(&Cli::parse(), std::env::var("DATABASE_URL").ok()).await
}
