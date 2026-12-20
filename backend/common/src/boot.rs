//! Boilerplate shared by service binaries and secret-holding types.

/// `main` of the gRPC service crate `$svc`, which provides `config::Config` (with `from_env`,
/// `grpc_addr` and `health_addr`) and `startup::build`: logging, config, serve until shutdown.
#[macro_export]
macro_rules! service_main {
    ($name:literal, $svc:ident) => {
        #[tokio::main]
        async fn main() -> $crate::anyhow::Result<()> {
            $crate::telemetry::init($name);
            let cfg = $svc::config::Config::from_env()?;
            let at = $crate::grpc::Endpoints {
                name: $name,
                grpc: cfg.grpc_addr,
                health: cfg.health_addr,
            };
            $crate::grpc::run(at, $svc::startup::build(&cfg), $crate::shutdown::signal()).await
        }
    };
}

/// A `Debug` that prints only the type name, for types that hold secrets or live connections.
#[macro_export]
macro_rules! opaque_debug {
    ($t:ty) => {
        impl ::std::fmt::Debug for $t {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.debug_struct(stringify!($t)).finish_non_exhaustive()
            }
        }
    };
}

#[cfg(test)]
mod tests {
    struct Holder {
        _secret: &'static str,
    }
    opaque_debug!(Holder);

    #[test]
    fn opaque_debug_never_prints_fields() {
        let shown = format!("{:?}", Holder { _secret: "hunter2" });
        assert_eq!(shown, "Holder { .. }");
    }
}
