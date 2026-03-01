FROM rust:slim AS builder

WORKDIR /usr/src/app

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
COPY --from=builder /usr/src/app/target/release/sentinel /opt/sentinel/sentinel

# Add entrypoint script
COPY entrypoint.sh /opt/sentinel/entrypoint.sh
RUN chmod +x /opt/sentinel/entrypoint.sh

ENV ROOT_IP="0.0.0.0"
ENV ROOT_PORT="1612"

# Expose port so clients can connect
EXPOSE 1612

ENTRYPOINT ["/opt/sentinel/entrypoint.sh"]
