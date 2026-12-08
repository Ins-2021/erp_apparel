use axum::http::{header, Method};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

mod audit;
mod auth;
mod bootstrap;
mod config;
mod db;
mod docno;
mod error;
mod modules;
mod pagination;
mod permissions;
mod state;
mod timeutil;

use config::Config;
use state::AppState;

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let config = Config::from_env();
    tracing::info!("连接数据库...");
    let pool = db::connect(&config).await?;
    tracing::info!("执行数据库迁移...");
    sqlx::migrate!("./migrations").run(&pool).await?;
    let redis = db::connect_redis(&config.redis_url).await?;

    let state = AppState::new(pool, redis, config.clone());
    bootstrap::ensure_admin(&state.db, &state.config).await?;

    let cors = build_cors(&config);

    // 认证中间件挂载在 /api 之下，中间件看到的 path 已去掉 /api 前缀
    let api = Router::new()
        .merge(auth::router())
        .merge(modules::router())
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            auth::middleware::auth_middleware,
        ));

    let app = Router::new()
        .route("/health", get(health))
        .nest("/api", api)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!("服务已启动，监听 {}", config.bind_addr);
    axum::serve(listener, app).await?;
    Ok(())
}

fn build_cors(config: &Config) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
        ]);

    if config.cors_origins.iter().any(|o| o == "*") {
        base.allow_origin(Any)
    } else {
        let origins = config
            .cors_origins
            .iter()
            .filter_map(|o| o.parse().ok())
            .collect::<Vec<_>>();
        base.allow_origin(origins)
    }
}
