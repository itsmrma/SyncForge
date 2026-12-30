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

# build-essential + python3-dev are needed to compile `webrtcvad` (a
# ffsubsync dependency) from source on platforms without prebuilt wheels
# (notably linux/arm64); they are purged again in the same layer.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential \
        ca-certificates \
        curl \
        ffmpeg \
        gosu \
        mkvtoolnix \
        python3 \
        python3-dev \
        python3-pip \
    && pip3 install --no-cache-dir --break-system-packages ffsubsync \
    && apt-get purge -y build-essential python3-dev \
    && apt-get autoremove -y \
    && rm -rf /var/lib/apt/lists/*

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

# The health endpoint lives under the configured base path, so normalize
# SYNCFORGE_BASE_PATH to `/.../` (empty -> `/`) before appending `api/health`.
HEALTHCHECK --interval=30s --timeout=5s --start-period=15s --retries=3 \
    CMD base="${SYNCFORGE_BASE_PATH:-}"; base="/${base#/}"; base="${base%/}/"; curl -fsS "http://127.0.0.1:${SYNCFORGE_PORT:-8080}${base}api/health" || exit 1

ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]