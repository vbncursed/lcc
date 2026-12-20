//! Generates gRPC clients, servers and messages from `proto/**/*.proto`.
//!
//! Uses `protoc` from `PATH` (or the `PROTOC` environment variable).

const PROTOS: [&str; 5] = [
    "proto/auth/v1/auth.proto",
    "proto/catalog/v1/catalog.proto",
    "proto/calc/v1/calc.proto",
    "proto/assessments/v1/assessments.proto",
    "proto/downloads/v1/downloads.proto",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // prost-build emits no rerun directives itself; without one cargo would
    // rerun this script on any change in the package.
    println!("cargo::rerun-if-changed=proto");
    tonic_prost_build::configure().compile_protos(&PROTOS, &["proto"])?;
    Ok(())
}
