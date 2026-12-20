FROM node:24-bookworm-slim AS web
WORKDIR /frontend
COPY apps/renge/package*.json ./
COPY apps/renge/resources/candidates.mjs resources/
RUN npm ci --ignore-scripts --no-audit --no-fund && npm run build

FROM rust:1.100-slim-bookworm AS rust
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY adapters adapters
COPY usecases usecases
COPY libs libs
COPY domains domains
COPY apps/renge/Cargo.toml apps/renge/build.rs apps/renge/
COPY apps/renge/database apps/renge/database
COPY apps/renge/src apps/renge/src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build -p renge --release --locked && cp target/release/renge /renge

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl sqlite3 && useradd --uid 10001 -m renge && install -d -o renge -g renge /app /app/storage /data
WORKDIR /app
COPY --from=rust /renge /usr/local/bin/renge
COPY --from=web /frontend/public public
COPY apps/renge/resources resources
USER renge
CMD ["renge"]
