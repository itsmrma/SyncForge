# syntax=docker/dockerfile:1

# ---------------------------------------------------------------------------
# Stage 1 -- build the mobile PWA bundle served by the headless web server.
# ---------------------------------------------------------------------------
FROM node:22-bookworm-slim AS web-build
WORKDIR /build/web-mobile
COPY web-mobile/package.json web-mobile/package-lock.json ./
RUN npm ci
COPY web-mobile/ ./
RUN npm run build

# ---------------------------------------------------------------------------
# Stage 2 -- build the headless syncforge-web binary.
# The `web` feature pulls in only axum/tokio/rustls stack dependencies, so no
# GUI/WebKit system packages are required in this stage.
# ---------------------------------------------------------------------------
FROM rust:1.92-bookworm AS rust-build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY vendor/glib ./vendor/glib
COPY src-tauri ./src-tauri
RUN cargo build --release --no-default-features --features web --bin syncforge-web

# ---------------------------------------------------------------------------
# Stage 3 -- slim runtime with the media tooling SyncForge shells out to.
# ---------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
        ffmpeg \
        gosu \
        mkvtoolnix \
        python3 \
        python3-pip \
    && rm -rf /var/lib/apt/lists/* \
    && pip3 install --no-cache-dir --break-system-packages ffsubsync

COPY --from=rust-build /build/target/release/syncforge-web /usr/local/bin/syncforge-web
COPY --from=web-build /build/web-mobile/dist /app/static
COPY docker/entrypoint.sh /usr/local/bin/entrypoint.sh
RUN chmod 0755 /usr/local/bin/entrypoint.sh \
    && mkdir -p /config /media/source /media/dest

ENV SYNCFORGE_PORT=8080 \
    SYNCFORGE_STATIC_DIR=/app/static \
    SYNCFORGE_CONFIG_DIR=/config \
    SYNCFORGE_SOURCE_DIRS=/media/source \
    SYNCFORGE_DEST_DIR=/media/dest \
    PUID=1000 \
    PGID=1000 \
    UMASK=022

WORKDIR /app

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${SYNCFORGE_PORT:-8080}/api/health" || exit 1

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]