# syntax=docker/dockerfile:1

FROM rust:1-bookworm AS builder

WORKDIR /app

# Copy workspace manifests and source
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

# Build only the server binary in release mode
RUN cargo build --release --locked --bin tl-server \
    && strip /app/target/release/tl-server

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home /data --shell /usr/sbin/nologin tasklist \
    && mkdir -p /data /attachments \
    && chown tasklist:tasklist /data /attachments

COPY --from=builder /app/target/release/tl-server /usr/local/bin/tl-server

ENV TL_BIND=0.0.0.0:7392 \
    TL_DB=/data/tasklist.db \
    TL_ATTACHMENTS_DIR=/attachments \
    RUST_LOG=info

EXPOSE 7392
VOLUME ["/data", "/attachments"]

USER tasklist
WORKDIR /data

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${TL_BIND##*:}/health" || exit 1

ENTRYPOINT ["/usr/local/bin/tl-server"]
