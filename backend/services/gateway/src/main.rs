use gateway::{config::Config, startup};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::telemetry::init("gateway");

    startup::run(Config::from_env()?, common::shutdown::signal()).await
}
