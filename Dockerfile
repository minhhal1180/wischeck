# Bản chạy bằng Docker: dùng cho demo dự phòng trên laptop (docker compose up) và thử nhanh.
# Production dùng binary + systemd (xem deploy/README.md).
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
# Dùng toolchain có sẵn trong image thay vì tải thêm theo rust-toolchain.toml
RUN rm -f rust-toolchain.toml \
 && cargo build --release -p app --locked \
 && strip target/release/wischeck

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --home-dir /app wischeck
WORKDIR /app
COPY --from=build /src/target/release/wischeck /app/wischeck
COPY static /app/static
COPY assets /app/assets
RUN mkdir -p /app/data/cards && chown -R wischeck /app/data
ENV BIND_ADDR=0.0.0.0:8080 \
    STATIC_DIR=/app/static \
    FONT_DIR=/app/assets/fonts \
    CARD_CACHE_DIR=/app/data/cards \
    RUST_LOG=info,sqlx=warn,tower_http=warn
USER wischeck
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1
CMD ["/app/wischeck", "serve"]
