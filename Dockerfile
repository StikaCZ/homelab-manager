# Homelab Manager, web version: the same app in a browser, from a container.
# Build:  docker build -t homelab-manager .
# Run:    see docker/compose.yaml

# Works for amd64 (PCs), arm64 (Raspberry Pi 4/5, ARM servers) and arm/v7 (older Pis):
# the builder stages run natively and cross-compile; only the last stage is per platform.

# 1. The pages (React), built for the web (VITE_WEB=1 makes them talk to /api).
FROM --platform=$BUILDPLATFORM node:22-bookworm-slim AS pages
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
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
COPY src-tauri/ ./
RUN T=$(cat /target); \
    if [ "$(uname -m)" = aarch64 ] && [ "$T" = aarch64-unknown-linux-gnu ]; then unset CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER; fi; \
    cargo build --release --no-default-features --features web --bin homelab-web --target "$T" \
 && cp "target/$T/release/homelab-web" /homelab-web

# 3. The image: the server, the pages and the tools it uses (ssh, rsync).
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends openssh-client rsync ca-certificates util-linux \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home --home-dir /data --uid 1000 homelab
COPY --from=server /homelab-web /usr/local/bin/homelab-web
COPY --from=pages /src/dist /app/dist
# Settings, the app's SSH key and the password hash all live in /data.
ENV HOME=/data HM_PORT=8080 HM_WEB_DIR=/app/dist
USER homelab
VOLUME /data
EXPOSE 8080
CMD ["homelab-web"]
