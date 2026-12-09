FROM rust:1-bookworm AS backend
WORKDIR /app
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && touch src/main.rs && cargo fetch --locked
COPY backend/src ./src
RUN cargo build --locked --release

FROM node:22-alpine AS frontend
WORKDIR /app
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM debian:bookworm-slim AS app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && install -d -o 10001 -g 10001 /data
COPY --from=backend /app/target/release/columbus-mqtt /usr/local/bin/columbus-mqtt
COPY --from=frontend /app/dist /ui
ENV DATA_DIR=/data UI_DIR=/ui
USER 10001:10001
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/columbus-mqtt"]

FROM eclipse-mosquitto:2 AS demo-broker
# Use the configuration directory allowed by the host Mosquitto profile.
RUN mkdir -p /etc/mosquitto && chmod 755 /etc/mosquitto
USER 1883:1883
COPY --chmod=644 demo/mosquitto.conf /etc/mosquitto/columbus.conf
CMD ["/usr/sbin/mosquitto", "-c", "/etc/mosquitto/columbus.conf"]

FROM eclipse-mosquitto:2 AS demo-publisher
USER 1883:1883
COPY --chmod=755 demo/publish.sh /usr/local/bin/columbus-publisher
ENTRYPOINT ["/usr/local/bin/columbus-publisher"]
