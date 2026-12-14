# Builds a static x86_64 binary and ships it on distroless.

FROM node:24-bookworm-slim AS web
WORKDIR /src/web
COPY web/package*.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS chef
RUN apt-get update && apt-get install -y --no-install-recommends musl-tools && rm -rf /var/lib/apt/lists/* \
 && rustup target add x86_64-unknown-linux-musl \
 && cargo install cargo-chef --locked
WORKDIR /src/server

# cargo-chef: dependencies compile in their own layer, which stays cached until
# Cargo.toml/Cargo.lock change, so a code-only push rebuilds just this crate.
FROM chef AS planner
COPY server/ ./
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS server
COPY --from=planner /src/server/recipe.json recipe.json
RUN cargo chef cook --release --target x86_64-unknown-linux-musl --recipe-path recipe.json
COPY server/ ./
COPY --from=web /src/web/build /src/web/build
RUN cargo build --release --target x86_64-unknown-linux-musl && mkdir -p /out/data

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=server /src/server/target/x86_64-unknown-linux-musl/release/kinfolio /app/kinfolio
# Owned by nonroot so a fresh named volume is writable. A bind mount must be chowned to 65532.
COPY --from=server --chown=65532:65532 /out/data /data
ENV DATA_DIR=/data PORT=8080 TZ=Europe/London
VOLUME /data
EXPOSE 8080
USER nonroot
HEALTHCHECK --interval=60s --timeout=5s --retries=3 CMD ["/app/kinfolio", "healthcheck"]
ENTRYPOINT ["/app/kinfolio"]
