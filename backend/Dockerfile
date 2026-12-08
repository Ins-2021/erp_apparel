# ---------- 构建阶段 ----------
FROM rust:1-slim-bookworm AS builder
WORKDIR /app

# 先只复制清单文件，利用 Docker 层缓存预编译依赖（避免每次改代码都重编依赖）
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && \
    cargo build --release && \
    rm -rf src

# 复制真实源码与迁移（migrations 由 sqlx::migrate! 在编译期嵌入二进制）
COPY src ./src
COPY migrations ./migrations
RUN touch src/main.rs && cargo build --release

# ---------- 运行阶段 ----------
FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata curl && \
    rm -rf /var/lib/apt/lists/* && \
    ln -snf /usr/share/zoneinfo/Asia/Shanghai /etc/localtime && echo Asia/Shanghai > /etc/timezone
ENV TZ=Asia/Shanghai

WORKDIR /app
COPY --from=builder /app/target/release/erp_apparel_backend /usr/local/bin/app

EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --start-period=20s --retries=6 \
    CMD curl -fsS http://localhost:8080/health || exit 1

ENTRYPOINT ["/usr/local/bin/app"]
