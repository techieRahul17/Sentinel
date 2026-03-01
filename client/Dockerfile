FROM rust:slim AS builder

WORKDIR /usr/src/app

# We only copy what's absolutely necessary. Cargo.toml, Cargo.lock, src
COPY Cargo.toml Cargo.lock ./
COPY src ./src

# Build it
RUN cargo build --release

FROM ubuntu:22.04

WORKDIR /opt/sentinel

# Install minimal dependencies (including tzdata so local time correctly renders in rust chrono)
RUN apt-get update && \
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends ca-certificates tzdata && \
    rm -rf /var/lib/apt/lists/*

# Copy the build artifact
COPY --from=builder /usr/src/app/target/release/sentinel-client /opt/sentinel/sentinel-client

# Add entrypoint
COPY entrypoint.sh /opt/sentinel/entrypoint.sh
RUN chmod +x /opt/sentinel/entrypoint.sh

# This sets environment variables to standard defaults
ENV CLIENT_ID="1"
ENV ROOT_IP="127.0.0.1"
ENV ROOT_PORT="1612"
ENV HEARTBEAT_INTERVAL="5"

ENTRYPOINT ["/opt/sentinel/entrypoint.sh"]
