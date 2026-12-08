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

/// 成品库存 UPSERT 累加并写入流水；qty 不足时返回 Conflict
pub async fn apply_finished_stock(
    conn: &mut sqlx::PgConnection,
    style_id: Uuid,
    color_id: Uuid,
    size_id: Uuid,
    warehouse_id: Uuid,
    delta: Decimal,
    source_type: &str,
    source_id: Option<Uuid>,
    created_by: Option<Uuid>,
    remark: Option<&str>,
) -> AppResult<()> {
    let qty: Decimal = sqlx::query_scalar(
        "INSERT INTO finished_stocks (style_id, color_id, size_id, warehouse_id, qty)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (style_id, color_id, size_id, warehouse_id)
         DO UPDATE SET qty = finished_stocks.qty + EXCLUDED.qty, version = finished_stocks.version + 1
         RETURNING qty",
    )
    .bind(style_id)
    .bind(color_id)
    .bind(size_id)
    .bind(warehouse_id)
    .bind(delta)
    .fetch_one(&mut *conn)
    .await?;
    if qty < Decimal::ZERO {
        return Err(AppError::Conflict("成品库存不足".into()));
    }

    let direction = if delta.is_sign_negative() { "OUT" } else { "IN" };
    let abs_qty = delta.abs();
    let txn_no = docno::next_no(conn, "FTX").await?;
    sqlx::query(
        "INSERT INTO finished_txns
         (txn_no, style_id, color_id, size_id, warehouse_id, direction, qty,
          source_type, source_id, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
    )
    .bind(&txn_no)
    .bind(style_id)
    .bind(color_id)
    .bind(size_id)
    .bind(warehouse_id)
    .bind(direction)
    .bind(abs_qty)
    .bind(source_type)
    .bind(source_id)
    .bind(remark)
    .bind(created_by)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

const INBOUND_SELECT: &str = "jsonb_build_object(
    'id', fi.id, 'inbound_no', fi.inbound_no,
    'production_order_id', fi.production_order_id, 'order_no', o.order_no,
    'style_id', o.style_id, 'style_no', s.style_no, 'style_name', s.name,
    'warehouse_id', fi.warehouse_id, 'warehouse_name', w.name,
    'status', fi.status, 'remark', fi.remark, 'created_at', fi.created_at, 'posted_at', fi.posted_at
)";

const INBOUND_LINES: &str = "jsonb_build_object('lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
     'id', l.id, 'production_order_spec_id', l.production_order_spec_id,
     'color_name', col.name, 'size_name', sz.name, 'qty', l.qty::text, 'over_plan_reason', l.over_plan_reason)
     ORDER BY col.name, sz.sort_order)
     FROM finished_inbound_lines l
     JOIN production_order_specs ps ON ps.id = l.production_order_spec_id
     JOIN colors col ON col.id = ps.color_id
     JOIN sizes sz ON sz.id = ps.size_id
     WHERE l.inbound_id = fi.id), '[]'::jsonb))";

fn inbound_from() -> &'static str {
    "FROM finished_inbounds fi
     JOIN production_orders o ON o.id = fi.production_order_id
     JOIN styles s ON s.id = o.style_id
     JOIN warehouses w ON w.id = fi.warehouse_id"
}

async fn load_inbound_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let row = sqlx::query(&format!(
        "SELECT ({}) || {} AS data {} WHERE fi.id = $1",
        INBOUND_SELECT,
        INBOUND_LINES,
        inbound_from()
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::NotFound("成品入库单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

#[derive(Deserialize)]
pub struct StockQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    warehouse_id: Option<Uuid>,
}

pub async fn list_stocks(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<StockQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_finished,
            user.permissions.view_all_data,
            user.permissions.manage_sales,
        ],
        "查看成品库存",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finished_stocks fs
         JOIN styles s ON s.id = fs.style_id
         WHERE ($1::text IS NULL OR s.name ILIKE $1 OR s.style_no ILIKE $1)
           AND ($2::uuid IS NULL OR fs.warehouse_id = $2)",
    )
    .bind(&kw)
    .bind(q.warehouse_id)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'style_id', fs.style_id, 'style_no', s.style_no, 'style_name', s.name,
            'color_name', col.name, 'size_name', sz.name, 'warehouse_name', w.name,
            'qty', fs.qty::text
         ) AS data
         FROM finished_stocks fs
         JOIN styles s ON s.id = fs.style_id
         JOIN colors col ON col.id = fs.color_id
         JOIN sizes sz ON sz.id = fs.size_id
         JOIN warehouses w ON w.id = fs.warehouse_id
         WHERE ($1::text IS NULL OR s.name ILIKE $1 OR s.style_no ILIKE $1)
           AND ($2::uuid IS NULL OR fs.warehouse_id = $2)
         ORDER BY s.style_no, col.name, sz.sort_order
         LIMIT $3 OFFSET $4",
    )
    .bind(&kw)
    .bind(q.warehouse_id)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct TxnQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    warehouse_id: Option<Uuid>,
}

pub async fn list_txns(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<TxnQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_finished,
            user.permissions.view_all_data,
            user.permissions.manage_sales,
        ],
        "查看成品流水",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finished_txns ft
         JOIN styles s ON s.id = ft.style_id
         WHERE ($1::text IS NULL OR ft.txn_no ILIKE $1 OR s.name ILIKE $1 OR s.style_no ILIKE $1)
           AND ($2::uuid IS NULL OR ft.warehouse_id = $2)",
    )
    .bind(&kw)
    .bind(q.warehouse_id)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', ft.id, 'txn_no', ft.txn_no,
            'style_id', ft.style_id, 'style_no', s.style_no, 'style_name', s.name,
            'color_name', col.name, 'size_name', sz.name, 'warehouse_name', w.name,
            'direction', ft.direction, 'qty', ft.qty::text,
            'source_type', ft.source_type, 'source_id', ft.source_id,
            'remark', ft.remark, 'created_at', ft.created_at
         ) AS data
         FROM finished_txns ft
         JOIN styles s ON s.id = ft.style_id
         JOIN colors col ON col.id = ft.color_id
         JOIN sizes sz ON sz.id = ft.size_id
         JOIN warehouses w ON w.id = ft.warehouse_id
         WHERE ($1::text IS NULL OR ft.txn_no ILIKE $1 OR s.name ILIKE $1 OR s.style_no ILIKE $1)
           AND ($2::uuid IS NULL OR ft.warehouse_id = $2)
         ORDER BY ft.created_at DESC
         LIMIT $3 OFFSET $4",
    )
    .bind(&kw)
    .bind(q.warehouse_id)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct InboundQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
    warehouse_id: Option<Uuid>,
}

pub async fn list_inbounds(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<InboundQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_finished,
            user.permissions.view_all_data,
            user.permissions.manage_sales,
        ],
        "查看成品入库",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR fi.inbound_no ILIKE $1 OR o.order_no ILIKE $1)
            AND ($2::text IS NULL OR fi.status = $2)
            AND ($3::uuid IS NULL OR fi.warehouse_id = $3)",
        inbound_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(q.warehouse_id)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR fi.inbound_no ILIKE $1 OR o.order_no ILIKE $1)
            AND ($2::text IS NULL OR fi.status = $2)
            AND ($3::uuid IS NULL OR fi.warehouse_id = $3)
         ORDER BY fi.created_at DESC LIMIT $4 OFFSET $5",
        INBOUND_SELECT,
        inbound_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(q.warehouse_id)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

pub async fn get_inbound(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_finished,
            user.permissions.view_all_data,
            user.permissions.manage_sales,
        ],
        "查看成品入库",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_inbound_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct InboundLineReq {
    pub production_order_spec_id: Uuid,
    pub qty: Decimal,
    pub over_plan_reason: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateInboundReq {
    pub production_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub lines: Vec<InboundLineReq>,
}

pub async fn create_inbound(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateInboundReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_finished, "成品入库")?;
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一行入库明细".into()));
    }
    for l in &req.lines {
        if l.qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("入库数量必须大于 0".into()));
        }
    }

    let mut tx = state.db.begin().await?;

    // 幂等：同一提交人 + 幂等键，直接返回既有单据
    if let Some(key) = req.idempotency_key.as_deref() {
        if !key.trim().is_empty() {
            if let Some(existing_id) =
                sqlx::query_scalar::<_, Uuid>(
                    "SELECT id FROM finished_inbounds WHERE created_by = $1 AND idempotency_key = $2",
                )
                .bind(user.account_id)
                .bind(key)
                .fetch_optional(&mut *tx)
                .await?
            {
                let data = load_inbound_json(&mut tx, existing_id).await?;
                tx.commit().await?;
                return Ok(Json(data));
            }
        }
    }

    let order_status: String = sqlx::query_scalar("SELECT status FROM production_orders WHERE id = $1")
        .bind(req.production_order_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("生产单不存在".into()))?;
    if order_status != "CONFIRMED" && order_status != "CLOSED" {
        return Err(AppError::Conflict("生产单未确认，无法创建成品入库".into()));
    }

    let inbound_no = docno::next_no(&mut tx, "FI").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO finished_inbounds
         (inbound_no, production_order_id, warehouse_id, status, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,'DRAFT',$4,$5,$6) RETURNING id",
    )
    .bind(&inbound_no)
    .bind(req.production_order_id)
    .bind(req.warehouse_id)
    .bind(&req.remark)
    .bind(req.idempotency_key.as_deref())
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for l in &req.lines {
        sqlx::query(
            "INSERT INTO finished_inbound_lines (inbound_id, production_order_spec_id, qty, over_plan_reason)
             VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(l.production_order_spec_id)
        .bind(l.qty)
        .bind(&l.over_plan_reason)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "finished_inbound",
        Some(&id.to_string()),
        json!({ "inbound_no": inbound_no, "lines": req.lines.len() }),
    )
    .await?;
    let data = load_inbound_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn post_inbound(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_finished, "成品入库过账")?;
    let mut tx = state.db.begin().await?;

    let row = sqlx::query_as::<_, (String, Uuid, Uuid)>(
        "SELECT status, production_order_id, warehouse_id FROM finished_inbounds WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("成品入库单不存在".into()))?;
    let (status, order_id, warehouse_id) = row;
    if status != "DRAFT" {
        return Err(AppError::Conflict("仅草稿状态的入库单可过账".into()));
    }

    let style_id: Uuid = sqlx::query_scalar("SELECT style_id FROM production_orders WHERE id = $1")
        .bind(order_id)
        .fetch_one(&mut *tx)
        .await?;

    let lines = sqlx::query_as::<_, (Uuid, Decimal, Option<String>)>(
        "SELECT production_order_spec_id, qty, over_plan_reason
         FROM finished_inbound_lines WHERE inbound_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    if lines.is_empty() {
        return Err(AppError::BadRequest("入库单没有明细".into()));
    }

    for (spec_id, qty, reason) in &lines {
        let spec = sqlx::query_as::<_, (Uuid, Uuid, i32)>(
            "SELECT color_id, size_id, plan_qty FROM production_order_specs WHERE id = $1",
        )
        .bind(spec_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("生产规格不存在".into()))?;
        let (color_id, size_id, plan_qty) = spec;

        let posted: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(l.qty), 0) FROM finished_inbound_lines l
             JOIN finished_inbounds fi ON fi.id = l.inbound_id
             WHERE l.production_order_spec_id = $1 AND fi.status = 'POSTED'",
        )
        .bind(spec_id)
        .fetch_one(&mut *tx)
        .await?;

        let need_reason = posted + *qty > Decimal::from(plan_qty);
        let has_reason = reason.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
        if need_reason && !has_reason {
            return Err(AppError::BadRequest("入库数量超出计划数量，须填写超产原因".into()));
        }

        apply_finished_stock(
            &mut *tx,
            style_id,
            color_id,
            size_id,
            warehouse_id,
            *qty,
            "FINISHED_INBOUND",
            Some(id),
            Some(user.account_id),
            None,
        )
        .await?;
    }

    sqlx::query("UPDATE finished_inbounds SET status = 'POSTED', posted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "POST",
        "finished_inbound",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_inbound_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn cancel_inbound(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_finished, "成品入库")?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE finished_inbounds SET status = 'CANCELLED' WHERE id = $1 AND status = 'DRAFT'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的入库单可作废".into()));
    }
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CANCEL",
        "finished_inbound",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_inbound_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/finished-stocks", get(list_stocks))
        .route("/finished-txns", get(list_txns))
        .route("/finished-inbounds", get(list_inbounds).post(create_inbound))
        .route("/finished-inbounds/:id", get(get_inbound))
        .route("/finished-inbounds/:id/post", post(post_inbound))
        .route("/finished-inbounds/:id/cancel", post(cancel_inbound))
}
