# syntax=docker/dockerfile:1
# Homelab Manager, web version: the same app in a browser, from a container.
# Build:  docker build -t homelab-manager .
# Run:    see docker/compose.yaml (or the README)

# Works for amd64 (PCs), arm64 (Raspberry Pi 4/5, ARM servers) and arm/v7 (older Pis):
# the builder stages run natively and cross-compile; only the last stage is per platform.

# 1. The pages (React), built for the web (VITE_WEB=1 makes them talk to /api).
FROM --platform=$BUILDPLATFORM node:22-bookworm-slim AS pages
WORKDIR /src
# Dependencies first, so they're cached until package-lock.json changes.
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
# Then only what the pages need (not the Rust code, docs, etc.).
COPY index.html vite.config.ts tsconfig.json ./
COPY src ./src
ENV VITE_WEB=1
RUN npm run build

# 2. The server (Rust), without the desktop window, compiled for the target platform.
FROM --platform=$BUILDPLATFORM rust:1-slim-bookworm AS server
ARG TARGETARCH
ARG TARGETVARIANT
RUN set -e; case "$TARGETARCH$TARGETVARIANT" in \
      amd64) T=x86_64-unknown-linux-gnu; PKGS="" ;; \
      arm64) T=aarch64-unknown-linux-gnu; PKGS="gcc-aarch64-linux-gnu libc6-dev-arm64-cross" ;; \
      armv7) T=armv7-unknown-linux-gnueabihf; PKGS="gcc-arm-linux-gnueabihf libc6-dev-armhf-cross" ;; \
      *) echo "Unsupported platform: $TARGETARCH$TARGETVARIANT" >&2; exit 1 ;; \
    esac; \
    if [ "$(uname -m)" = aarch64 ] && [ "$TARGETARCH" = arm64 ]; then PKGS=""; fi; \
    if [ -n "$PKGS" ]; then apt-get update && apt-get install -y --no-install-recommends $PKGS && rm -rf /var/lib/apt/lists/*; fi; \
    rustup target add "$T"; echo "$T" > /target
# (Build scripts still compile for the builder itself with its normal gcc.)
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_LINKER=arm-linux-gnueabihf-gcc
WORKDIR /src/src-tauri
# Only what the web server needs (no desktop icons or window settings).
COPY src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/build.rs ./
COPY src-tauri/src ./src
RUN T=$(cat /target); \
    if [ "$(uname -m)" = aarch64 ] && [ "$T" = aarch64-unknown-linux-gnu ]; then unset CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER; fi; \
    cargo build --release --no-default-features --features web --bin homelab-web --target "$T" \
 && cp "target/$T/release/homelab-web" /homelab-web

# 3. The image: the server, the pages and the tools it uses.
FROM debian:bookworm-slim
LABEL org.opencontainers.image.title="Homelab Manager" \
      org.opencontainers.image.description="Run your home server's game servers, Jellyfin, backups and more from a browser." \
      org.opencontainers.image.source="https://github.com/StikaCZ/homelab-manager"
# tini: a tiny init, so "docker stop" reaches the app at once and no zombie processes pile up.
# util-linux: nsenter (local mode). openssh-client/rsync: managing a server over SSH instead.
RUN apt-get update \
 && apt-get install -y --no-install-recommends tini openssh-client rsync ca-certificates util-linux \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home --home-dir /data --uid 1000 homelab
COPY --from=server /homelab-web /usr/local/bin/homelab-web
COPY --from=pages /src/dist /app/dist
# Settings, the password hash (and the SSH key, if used) live in /data.
ENV HOME=/data HM_PORT=8080 HM_WEB_DIR=/app/dist
USER homelab
VOLUME /data
EXPOSE 8080
# Healthy = the web page answers.
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
  CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/${HM_PORT:-8080} && printf 'GET /api/health HTTP/1.0\\r\\n\\r\\n' >&3 && grep -q '\"ok\":true' <&3"]
# -s: with pid: host (local mode) tini is not process 1, so it registers as the one that cleans up finished processes.
ENTRYPOINT ["/usr/bin/tini", "-s", "--"]
CMD ["homelab-web"]
