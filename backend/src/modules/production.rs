use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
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

#[derive(Deserialize)]
struct OrderQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
}

#[derive(Deserialize)]
pub struct UpsertSpecReq {
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub plan_qty: i32,
}

#[derive(Deserialize)]
pub struct SpecMatrixReq {
    pub specs: Vec<UpsertSpecReq>,
}

#[derive(Deserialize)]
pub struct CreateOrderReq {
    pub style_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub plan_start_date: Option<chrono::NaiveDate>,
    pub plan_end_date: Option<chrono::NaiveDate>,
    pub remark: Option<String>,
    #[serde(default)]
    pub group_ids: Vec<Uuid>,
    #[serde(default)]
    pub employee_ids: Vec<Uuid>,
    #[serde(default)]
    pub specs: Vec<UpsertSpecReq>,
}

#[derive(Deserialize)]
pub struct UpdateOrderReq {
    pub customer_id: Option<Uuid>,
    pub plan_start_date: Option<chrono::NaiveDate>,
    pub plan_end_date: Option<chrono::NaiveDate>,
    pub remark: Option<String>,
}

async fn load_order_json(exec: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let row = sqlx::query(
        "SELECT jsonb_build_object(
            'id', o.id, 'order_no', o.order_no,
            'style_id', o.style_id, 'style_no', s.style_no, 'style_name', s.name,
            'customer_id', o.customer_id, 'customer_name', c.name,
            'plan_qty', o.plan_qty, 'plan_start_date', o.plan_start_date, 'plan_end_date', o.plan_end_date,
            'status', o.status, 'remark', o.remark, 'version', o.version, 'created_at', o.created_at
         ) || jsonb_build_object(
            'specs', COALESCE((SELECT jsonb_agg(jsonb_build_object(
                 'id', ps.id, 'color_id', ps.color_id, 'color_name', col.name,
                 'size_id', ps.size_id, 'size_name', sz.name, 'plan_qty', ps.plan_qty) ORDER BY col.name, sz.sort_order)
                 FROM production_order_specs ps
                 JOIN colors col ON col.id = ps.color_id
                 JOIN sizes sz ON sz.id = ps.size_id
                 WHERE ps.production_order_id = o.id), '[]'::jsonb),
            'group_ids', COALESCE((SELECT jsonb_agg(og.group_id) FROM production_order_groups og
                 WHERE og.production_order_id = o.id), '[]'::jsonb),
            'employee_ids', COALESCE((SELECT jsonb_agg(oe.employee_id) FROM production_order_employees oe
                 WHERE oe.production_order_id = o.id), '[]'::jsonb)
         ) AS data
         FROM production_orders o
         JOIN styles s ON s.id = o.style_id
         LEFT JOIN customers c ON c.id = o.customer_id
         WHERE o.id = $1",
    )
    .bind(id)
    .fetch_optional(exec)
    .await?
    .ok_or_else(|| AppError::NotFound("生产单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

pub async fn list_orders(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<OrderQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_production,
            user.permissions.view_all_data,
            user.permissions.view_group_data,
            user.permissions.submit_report,
            user.permissions.review_report,
        ],
        "查看生产单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM production_orders o JOIN styles s ON s.id = o.style_id
         WHERE ($1::text IS NULL OR o.order_no ILIKE $1 OR s.style_no ILIKE $1 OR s.name ILIKE $1)
           AND ($2::text IS NULL OR o.status = $2)",
    )
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', o.id, 'order_no', o.order_no, 'style_id', o.style_id,
            'style_no', s.style_no, 'style_name', s.name, 'customer_name', c.name,
            'plan_qty', o.plan_qty, 'plan_start_date', o.plan_start_date, 'plan_end_date', o.plan_end_date,
            'status', o.status, 'remark', o.remark, 'created_at', o.created_at
         ) AS data
         FROM production_orders o
         JOIN styles s ON s.id = o.style_id
         LEFT JOIN customers c ON c.id = o.customer_id
         WHERE ($1::text IS NULL OR o.order_no ILIKE $1 OR s.style_no ILIKE $1 OR s.name ILIKE $1)
           AND ($2::text IS NULL OR o.status = $2)
         ORDER BY o.created_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(&kw)
    .bind(&q.status)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

pub async fn get_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_production,
            user.permissions.view_all_data,
            user.permissions.view_group_data,
            user.permissions.submit_report,
            user.permissions.review_report,
        ],
        "查看生产单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_order_json(&mut conn, id).await?))
}

pub async fn create_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateOrderReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_production, "生产单管理")?;
    if req.specs.is_empty() {
        return Err(AppError::BadRequest("请至少录入一个颜色×尺码规格".into()));
    }

    let mut tx = state.db.begin().await?;
    let order_no = docno::next_no(&mut tx, "PO").await?;
    let plan_qty: i32 = req.specs.iter().map(|s| s.plan_qty).sum();

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO production_orders
         (order_no, style_id, customer_id, plan_qty, plan_start_date, plan_end_date, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(&order_no)
    .bind(req.style_id)
    .bind(req.customer_id)
    .bind(plan_qty)
    .bind(req.plan_start_date)
    .bind(req.plan_end_date)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for s in &req.specs {
        if s.plan_qty < 0 {
            return Err(AppError::BadRequest("规格数量不能为负".into()));
        }
        sqlx::query(
            "INSERT INTO production_order_specs (production_order_id, color_id, size_id, plan_qty)
             VALUES ($1,$2,$3,$4)
             ON CONFLICT (production_order_id, color_id, size_id)
             DO UPDATE SET plan_qty = EXCLUDED.plan_qty",
        )
        .bind(id)
        .bind(s.color_id)
        .bind(s.size_id)
        .bind(s.plan_qty)
        .execute(&mut *tx)
        .await?;
    }
    for g in &req.group_ids {
        sqlx::query(
            "INSERT INTO production_order_groups (production_order_id, group_id) VALUES ($1,$2)
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(g)
        .execute(&mut *tx)
        .await?;
    }
    for e in &req.employee_ids {
        sqlx::query(
            "INSERT INTO production_order_employees (production_order_id, employee_id) VALUES ($1,$2)
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(e)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "production_order",
        Some(&id.to_string()),
        json!({ "order_no": order_no, "plan_qty": plan_qty }),
    )
    .await?;
    let data = load_order_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn update_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateOrderReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_production, "生产单管理")?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE production_orders SET
            customer_id = COALESCE($2, customer_id),
            plan_start_date = COALESCE($3, plan_start_date),
            plan_end_date = COALESCE($4, plan_end_date),
            remark = COALESCE($5, remark),
            updated_at = now(), version = version + 1
         WHERE id = $1 AND status = 'DRAFT'",
    )
    .bind(id)
    .bind(req.customer_id)
    .bind(req.plan_start_date)
    .bind(req.plan_end_date)
    .bind(&req.remark)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的生产单可修改".into()));
    }
    audit::record(&mut tx, Some(user.account_id), "UPDATE", "production_order", Some(&id.to_string()), json!({})).await?;
    let data = load_order_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn set_specs(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<SpecMatrixReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_production, "生产单管理")?;
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM production_orders WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("生产单不存在".into()))?;
    if status != "DRAFT" {
        return Err(AppError::Conflict("仅草稿状态可调整规格".into()));
    }

    sqlx::query("DELETE FROM production_order_specs WHERE production_order_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let mut total = 0i32;
    for s in &req.specs {
        if s.plan_qty < 0 {
            return Err(AppError::BadRequest("规格数量不能为负".into()));
        }
        total += s.plan_qty;
        sqlx::query(
            "INSERT INTO production_order_specs (production_order_id, color_id, size_id, plan_qty)
             VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(s.color_id)
        .bind(s.size_id)
        .bind(s.plan_qty)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE production_orders SET plan_qty = $2, updated_at = now(), version = version + 1 WHERE id = $1")
        .bind(id)
        .bind(total)
        .execute(&mut *tx)
        .await?;

    audit::record(&mut tx, Some(user.account_id), "SET_SPECS", "production_order", Some(&id.to_string()), json!({ "plan_qty": total })).await?;
    let data = load_order_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

async fn transition(
    state: &AppState,
    user: &CurrentUser,
    id: Uuid,
    from: &[&str],
    to: &str,
) -> AppResult<Value> {
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM production_orders WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("生产单不存在".into()))?;
    if !from.contains(&status.as_str()) {
        return Err(AppError::Conflict(format!("当前状态 {status} 不允许该操作")));
    }
    if to == "CONFIRMED" {
        let spec_cnt: i64 =
            sqlx::query_scalar("SELECT count(*) FROM production_order_specs WHERE production_order_id = $1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if spec_cnt == 0 {
            return Err(AppError::BadRequest("确认前须先录入规格矩阵".into()));
        }
    }
    sqlx::query("UPDATE production_orders SET status = $2, updated_at = now(), version = version + 1 WHERE id = $1")
        .bind(id)
        .bind(to)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Some(user.account_id), "TRANSITION", "production_order", Some(&id.to_string()), json!({ "from": status, "to": to })).await?;
    let data = load_order_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(data)
}

pub async fn confirm_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_production, "生产单管理")?;
    Ok(Json(transition(&state, &user, id, &["DRAFT"], "CONFIRMED").await?))
}

pub async fn close_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_production, "生产单管理")?;
    Ok(Json(transition(&state, &user, id, &["CONFIRMED"], "CLOSED").await?))
}

pub async fn cancel_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_production, "生产单管理")?;
    Ok(Json(transition(&state, &user, id, &["DRAFT", "CONFIRMED"], "CANCELLED").await?))
}

#[derive(Deserialize)]
pub struct CreateReportCodeReq {
    pub process_id: Uuid,
}

pub async fn create_report_code(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<CreateReportCodeReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_production, "生产单管理")?;
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM production_orders WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("生产单不存在".into()))?;
    if status != "CONFIRMED" {
        return Err(AppError::Conflict("仅已确认生产单可签发报工码".into()));
    }

    let mut code = String::new();
    for _ in 0..5 {
        let candidate = format!(
            "RC{}",
            &Uuid::new_v4().simple().to_string().to_uppercase()[..10]
        );
        let exists: i64 = sqlx::query_scalar("SELECT count(*) FROM report_codes WHERE code = $1")
            .bind(&candidate)
            .fetch_one(&mut *tx)
            .await?;
        if exists == 0 {
            code = candidate;
            break;
        }
    }
    if code.is_empty() {
        return Err(AppError::Internal(anyhow::anyhow!("报工码生成失败")));
    }

    sqlx::query(
        "INSERT INTO report_codes (code, production_order_id, process_id, created_by)
         VALUES ($1,$2,$3,$4)",
    )
    .bind(&code)
    .bind(id)
    .bind(req.process_id)
    .bind(user.account_id)
    .execute(&mut *tx)
    .await?;

    audit::record(&mut tx, Some(user.account_id), "CREATE_REPORT_CODE", "production_order", Some(&id.to_string()), json!({ "code": code })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "code": code })))
}

pub async fn resolve_report_code(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(code): Path<String>,
) -> AppResult<Json<Value>> {
    require_any(
        &[user.permissions.submit_report, user.permissions.manage_production, user.permissions.view_all_data],
        "解析报工码",
    )?;
    let row = sqlx::query(
        "SELECT jsonb_build_object(
            'code', rc.code, 'production_order_id', rc.production_order_id, 'order_no', o.order_no,
            'style_no', s.style_no, 'style_name', s.name, 'process_id', rc.process_id,
            'process_name', p.name, 'is_active', rc.is_active
         ) AS data
         FROM report_codes rc
         JOIN production_orders o ON o.id = rc.production_order_id
         JOIN styles s ON s.id = o.style_id
         JOIN processes p ON p.id = rc.process_id
         WHERE rc.code = $1",
    )
    .bind(&code)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("报工码无效".into()))?;
    Ok(Json(row.get::<Value, _>("data")))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/production-orders", get(list_orders).post(create_order))
        .route("/production-orders/:id", get(get_order).patch(update_order))
        .route("/production-orders/:id/specs", post(set_specs))
        .route("/production-orders/:id/confirm", post(confirm_order))
        .route("/production-orders/:id/close", post(close_order))
        .route("/production-orders/:id/cancel", post(cancel_order))
        .route("/production-orders/:id/report-codes", post(create_report_code))
        .route("/report-codes/:code", get(resolve_report_code))
}
