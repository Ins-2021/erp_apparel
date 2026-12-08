pub mod account;
pub mod cutting;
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

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(account::router())
        .merge(masterdata::router())
        .merge(production::router())
        .merge(cutting::router())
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
