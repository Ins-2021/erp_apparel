use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::audit;
use crate::auth::CurrentUser;
use crate::docno;
use crate::error::{AppError, AppResult};
use crate::pagination::{Page, PageQuery};
use crate::permissions::require_any;
use crate::state::AppState;

const OS_SELECT: &str = "jsonb_build_object(
    'id', oo.id, 'order_no', oo.order_no,
    'factory_id', oo.factory_id, 'factory_name', f.name,
    'production_order_id', oo.production_order_id, 'production_order_no', po.order_no,
    'process_id', oo.process_id, 'process_name', p.name,
    'qty', oo.qty, 'unit_price', oo.unit_price::text, 'status', oo.status,
    'remark', oo.remark, 'created_at', oo.created_at
)";

fn os_from() -> &'static str {
    "FROM outsource_orders oo
     JOIN outsource_factories f ON f.id = oo.factory_id
     LEFT JOIN production_orders po ON po.id = oo.production_order_id
     LEFT JOIN processes p ON p.id = oo.process_id"
}

#[derive(Deserialize)]
pub struct OsQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
}

pub async fn list_outsource_orders(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<OsQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[user.permissions.manage_outsource, user.permissions.view_all_data],
        "查看外协单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR oo.order_no ILIKE $1 OR f.name ILIKE $1)
            AND ($2::text IS NULL OR oo.status = $2)",
        os_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR oo.order_no ILIKE $1 OR f.name ILIKE $1)
            AND ($2::text IS NULL OR oo.status = $2)
         ORDER BY oo.created_at DESC LIMIT $3 OFFSET $4",
        OS_SELECT,
        os_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct CreateOutsourceReq {
    pub factory_id: Uuid,
    pub production_order_id: Option<Uuid>,
    pub process_id: Option<Uuid>,
    pub qty: i32,
    pub unit_price: Decimal,
    pub remark: Option<String>,
}

pub async fn create_outsource_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateOutsourceReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_outsource, "外协加工")?;
    if req.qty <= 0 {
        return Err(AppError::BadRequest("外协数量必须大于 0".into()));
    }

    let mut tx = state.db.begin().await?;
    let order_no = docno::next_no(&mut tx, "OS").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO outsource_orders
         (order_no, factory_id, production_order_id, process_id, qty, unit_price, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(&order_no)
    .bind(req.factory_id)
    .bind(req.production_order_id)
    .bind(req.process_id)
    .bind(req.qty)
    .bind(req.unit_price)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "outsource_order",
        Some(&id.to_string()),
        json!({ "order_no": order_no, "qty": req.qty }),
    )
    .await?;

    let row = sqlx::query(&format!("SELECT {} AS data {} WHERE oo.id = $1", OS_SELECT, os_from()))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let data = row.get::<Value, _>("data");
    tx.commit().await?;
    Ok(Json(data))
}

async fn transition_os(state: &AppState, user: &CurrentUser, id: Uuid, from: &[&str], to: &str) -> AppResult<Value> {
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM outsource_orders WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("外协单不存在".into()))?;
    if !from.contains(&status.as_str()) {
        return Err(AppError::Conflict(format!("当前状态 {status} 不允许该操作")));
    }
    sqlx::query("UPDATE outsource_orders SET status = $2 WHERE id = $1")
        .bind(id)
        .bind(to)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(user.account_id),
        "TRANSITION",
        "outsource_order",
        Some(&id.to_string()),
        json!({ "from": status, "to": to }),
    )
    .await?;

    let row = sqlx::query(&format!("SELECT {} AS data {} WHERE oo.id = $1", OS_SELECT, os_from()))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let data = row.get::<Value, _>("data");
    tx.commit().await?;
    Ok(data)
}

pub async fn send_outsource_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_outsource, "外协加工")?;
    Ok(Json(transition_os(&state, &user, id, &["DRAFT"], "SENT").await?))
}

pub async fn receive_outsource_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_outsource, "外协加工")?;
    Ok(Json(transition_os(&state, &user, id, &["SENT"], "RECEIVED").await?))
}

pub async fn close_outsource_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_outsource, "外协加工")?;
    Ok(Json(transition_os(&state, &user, id, &["RECEIVED"], "CLOSED").await?))
}

pub async fn cancel_outsource_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_outsource, "外协加工")?;
    Ok(Json(transition_os(&state, &user, id, &["DRAFT", "SENT"], "CANCELLED").await?))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/outsource-orders", get(list_outsource_orders).post(create_outsource_order))
        .route("/outsource-orders/:id/send", post(send_outsource_order))
        .route("/outsource-orders/:id/receive", post(receive_outsource_order))
        .route("/outsource-orders/:id/close", post(close_outsource_order))
        .route("/outsource-orders/:id/cancel", post(cancel_outsource_order))
}
