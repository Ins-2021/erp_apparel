mod audit;
mod auth;
mod bootstrap;
mod config;
mod error;
mod modules;
mod paging;
mod rbac;
mod state;
mod util;

use std::net::SocketAddr;

use axum::http::header::HeaderValue;
use axum::http::Method;
use axum::routing::get;
use axum::Router;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::state::AppState;

async fn health() -> &'static str {
    "ok"
}

fn build_cors(origins: &[String]) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);
    if origins.iter().any(|o| o == "*") {
        base.allow_origin(Any)
    } else {
        let parsed: Vec<HeaderValue> = origins.iter().filter_map(|o| o.parse().ok()).collect();
        base.allow_origin(parsed)
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,sqlx=warn,tower_http=info")),
        )
        .init();

    let config = Config::from_env()?;
    let bind_addr = config.bind_addr.clone();
    let cors_origins = config.cors_origins.clone();

    let state = AppState::new(config).await?;

    // 确保系统至少存在一个启用的管理员账号（无则按环境变量创建）。
    bootstrap::ensure_admin(&state.db).await?;

    // 受保护路由统一挂载鉴权中间件（公开登录接口单独 nest）。
    let protected = modules::protected_router().route_layer(
        axum::middleware::from_fn_with_state(state.clone(), auth::middleware::require_auth),
    );

    let app = Router::new()
        .route("/api/health", get(health))
        .nest("/api", modules::public_router())
        .nest("/api", protected)
        .layer(build_cors(&cors_origins))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr: SocketAddr = bind_addr.parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("服装 ERP 后端已启动: http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
