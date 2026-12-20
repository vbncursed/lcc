use auth::{config::Config, startup};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::telemetry::init("auth");
    startup::serve(Config::from_env()?).await
}
