pub mod accounts;
pub mod finance;
pub mod finished;
pub mod inventory;
pub mod masterdata;
pub mod outsource;
pub mod production;
pub mod purchase;
pub mod reporting;
pub mod returns;
pub mod sales;
pub mod wages;

use axum::Router;

use crate::state::AppState;

/// 公开路由（无需鉴权）：登录。
pub fn public_router() -> Router<AppState> {
    accounts::public_router()
}

/// 受保护路由（需经鉴权中间件）：合并全部业务模块。
pub fn protected_router() -> Router<AppState> {
    Router::new()
        .merge(accounts::router())
        .merge(masterdata::router())
        .merge(production::router())
        .merge(reporting::router())
        .merge(wages::router())
        .merge(inventory::router())
        .merge(purchase::router())
        .merge(outsource::router())
        .merge(finished::router())
        .merge(sales::router())
        .merge(returns::router())
        .merge(finance::router())
}
