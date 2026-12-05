# Homelab Manager, web version: the same app in a browser, from a container.
# Build:  docker build -t homelab-manager .
# Run:    see docker/compose.yaml

# 1. The pages (React), built for the web (VITE_WEB=1 makes them talk to /api).
FROM node:22-bookworm-slim AS pages
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
ENV VITE_WEB=1
RUN npm run build

# 2. The server (Rust), without the desktop window.
FROM rust:1-slim-bookworm AS server
WORKDIR /src/src-tauri
COPY src-tauri/ ./
RUN cargo build --release --no-default-features --features web --bin homelab-web

# 3. The image: the server, the pages and the tools it uses (ssh, rsync).
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends openssh-client rsync ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home --home-dir /data --uid 1000 homelab
COPY --from=server /src/src-tauri/target/release/homelab-web /usr/local/bin/homelab-web
COPY --from=pages /src/dist /app/dist
# Settings, the app's SSH key and the password hash all live in /data.
ENV HOME=/data HM_PORT=8080 HM_WEB_DIR=/app/dist
USER homelab
VOLUME /data
EXPOSE 8080
CMD ["homelab-web"]
