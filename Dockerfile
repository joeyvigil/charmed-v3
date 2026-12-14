FROM node:26-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web ./
RUN npm run build

FROM rust:1-slim-trixie AS api
WORKDIR /api
# Cache dependency builds separately from source changes.
COPY api/Cargo.toml api/Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && touch src/lib.rs && cargo build --release --locked && rm -rf src
COPY api/migrations ./migrations
COPY api/src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

FROM debian:trixie-slim
# Certificates, for sending email over HTTPS.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=api /api/target/release/charmed /usr/local/bin/charmed
COPY --from=web /web/dist /srv/web
ENV LISTEN=0.0.0.0:8100 WEB_DIR=/srv/web PHOTO_DIR=/data/photos
USER nobody
EXPOSE 8100
CMD ["charmed"]
