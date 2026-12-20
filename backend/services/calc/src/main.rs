use calc::{config::Config, startup};
use common::grpc::{self, Endpoints};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    common::telemetry::init("calc");

    let cfg = Config::from_env()?;
    let at = Endpoints {
        name: "calc",
        grpc: cfg.grpc_addr,
        health: cfg.health_addr,
    };
    grpc::run(
        at,
        async { startup::build(&cfg) },
        common::shutdown::signal(),
    )
    .await
}
