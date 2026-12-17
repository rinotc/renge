FROM node:24-bookworm-slim AS web
WORKDIR /frontend
COPY apps/renge/package*.json ./
COPY apps/renge/resources/candidates.mjs resources/
RUN npm ci --ignore-scripts --no-audit --no-fund && npm run build

FROM rust:1.100-slim-bookworm AS rust
WORKDIR /src
COPY Cargo.toml ./
COPY libs libs
COPY domains domains
WORKDIR /src/apps/renge
COPY apps/renge/Cargo.* apps/renge/build.rs ./
RUN mkdir src && echo 'pub fn placeholder(){}' >src/lib.rs && echo 'fn main(){}' >src/main.rs && cargo build --release --locked && cargo clean -p renge --release
FROM rust AS service
COPY apps/renge/database database
COPY apps/renge/src src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl sqlite3 && useradd --uid 10001 -m renge && install -d -o renge -g renge /app /app/storage /data
WORKDIR /app
COPY --from=service /src/apps/renge/target/release/renge /usr/local/bin/renge
COPY --from=web /frontend/public public
COPY apps/renge/resources resources
USER renge
CMD ["renge"]
