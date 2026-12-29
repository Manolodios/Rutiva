# Multi-stage Rust + Dashboard build for Rutiva (context: repository root)
FROM node:22-slim AS web-builder

WORKDIR /build/dashboard
COPY dashboard/package.json dashboard/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY dashboard/ ./
RUN npm run build

FROM rust:1-bookworm AS builder

WORKDIR /build

COPY backend/Cargo.toml backend/Cargo.lock* ./backend/
COPY backend/src ./backend/src

WORKDIR /build/backend
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home rutiva

WORKDIR /app

COPY --from=builder /build/backend/target/release/rutiva-backend /app/rutiva-backend
COPY --from=web-builder /build/dashboard/dist /app/web
COPY landing /app/landing
COPY uploads /app/uploads
RUN chown -R rutiva:rutiva /app/uploads

USER rutiva

ENV HOST=0.0.0.0 \
    PORT=8000 \
    WEB_DIR=/app/web \
    LANDING_DIR=/app/landing \
    UPLOAD_DIR=/app/uploads

EXPOSE 8000

HEALTHCHECK --interval=15s --timeout=5s --start-period=20s --retries=5 \
    CMD curl -fsS "http://localhost:${PORT:-8000}/health" || exit 1

CMD ["/app/rutiva-backend"]
