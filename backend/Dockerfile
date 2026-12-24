# syntax=docker/dockerfile:1.7
# Build context: backend/   (docker build -f Dockerfile --target api|mcp backend)
FROM rust:1.99.1-bookworm AS builder
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p app -p mcp \
    && mkdir -p /out \
    && cp target/release/app target/release/mcp /out/

FROM debian:bookworm-slim AS runtime-base
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 scvc \
    && useradd --system --uid 10001 --gid scvc --no-create-home --shell /usr/sbin/nologin scvc
USER 10001:10001
ENV RUST_LOG=info

FROM runtime-base AS api
COPY --from=builder /out/app /usr/local/bin/app
COPY THIRD_PARTY_NOTICES.md /usr/share/doc/scvc/THIRD_PARTY_NOTICES.md
EXPOSE 8080
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/app"]

FROM runtime-base AS mcp
COPY --from=builder /out/mcp /usr/local/bin/mcp
ENV MALLOC_MMAP_THRESHOLD_=1048576
EXPOSE 8081
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/mcp"]
