# Build stage
FROM rust:1.94-slim as builder
WORKDIR /app

# Install system dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# Copy workspace files
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations
COPY .sqlx ./.sqlx

# Build the API binary
RUN cargo build --release -p api

# Runtime stage
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libpq5 \
    && rm -rf /var/lib/apt/lists/*

# Copy the binaries
COPY --from=builder /app/target/release/api /usr/local/bin/api
COPY --from=builder /app/target/release/ingest_gp /usr/local/bin/ingest_gp

# Copy migrations for sqlx
COPY migrations /migrations

# Set working directory
WORKDIR /app

# Expose port
EXPOSE 8080

# Run the API
CMD ["api"]