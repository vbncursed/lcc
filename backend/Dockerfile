# Multi-stage image for any workspace binary.
#
#   docker build --build-arg SERVICE=gateway -t lcc-gateway .
#
# SERVICE is the cargo package / binary name: gateway, auth, assessments,
# downloads, catalog, calc or catalog-import. Only that binary ends up in the image.

ARG RUST_IMAGE=rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94
ARG RUNTIME_IMAGE=debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e

FROM ${RUST_IMAGE} AS builder
ARG SERVICE
RUN test -n "$SERVICE" || { echo "build-arg SERVICE is required" >&2; exit 1; }

RUN apt-get update \
    && apt-get install -y --no-install-recommends protobuf-compiler libprotobuf-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY . .

# Dependency artifacts and the crates registry live in BuildKit cache mounts,
# so rebuilds only recompile changed crates and nothing cache-related ends up
# in an image layer. The binary is copied out of the cached target dir within
# the same RUN step.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo build --release --locked -p "$SERVICE" \
    && cp "target/release/$SERVICE" /usr/local/bin/app

FROM ${RUNTIME_IMAGE} AS runtime

RUN groupadd --system --gid 10001 app \
    && useradd --system --uid 10001 --gid app --no-create-home --shell /usr/sbin/nologin app

COPY --from=builder /usr/local/bin/app /usr/local/bin/app

USER 10001:10001
# Exec form: the service is PID 1 and receives SIGTERM directly.
ENTRYPOINT ["/usr/local/bin/app"]
