# ---- 构建阶段 ----
FROM rust:1.92-slim-bookworm AS builder
WORKDIR /app

# sqlx 使用 rustls，无需系统 OpenSSL；仅需基础构建工具（slim 镜像已含 gcc）。
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations

RUN cargo build --release --locked

# ---- 运行阶段 ----
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/erp_apparel_backend /usr/local/bin/backend

ENV APP_BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
CMD ["backend"]
