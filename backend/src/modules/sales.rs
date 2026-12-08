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
use crate::modules::finished::apply_finished_stock;
use crate::pagination::{Page, PageQuery};
use crate::permissions::require_any;
use crate::state::AppState;

const SO_SELECT: &str = "jsonb_build_object(
    'id', so.id, 'order_no', so.order_no,
    'customer_id', so.customer_id, 'customer_name', c.name,
    'status', so.status, 'remark', so.remark, 'version', so.version,
    'created_at', so.created_at, 'updated_at', so.updated_at
)";

const SO_LINES: &str = "jsonb_build_object('lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
    'id', l.id, 'style_id', l.style_id, 'style_no', st.style_no, 'style_name', st.name,
    'color_name', col.name, 'size_name', sz.name,
    'demand_qty', l.demand_qty::text, 'unit_price', l.unit_price::text, 'shipped_qty', l.shipped_qty::text)
    ORDER BY st.style_no, col.name, sz.sort_order)
    FROM sales_order_lines l
    JOIN styles st ON st.id = l.style_id
    JOIN colors col ON col.id = l.color_id
    JOIN sizes sz ON sz.id = l.size_id
    WHERE l.sales_order_id = so.id), '[]'::jsonb))";

fn so_from() -> &'static str {
    "FROM sales_orders so
     JOIN customers c ON c.id = so.customer_id"
}

async fn load_order_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let row = sqlx::query(&format!(
        "SELECT ({}) || {} AS data {} WHERE so.id = $1",
        SO_SELECT,
        SO_LINES,
        so_from()
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::NotFound("销售单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

#[derive(Deserialize)]
pub struct OrderQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
}

pub async fn list_orders(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<OrderQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_sales,
            user.permissions.view_all_data,
            user.permissions.manage_finished,
        ],
        "查看销售单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR so.order_no ILIKE $1 OR c.name ILIKE $1)
            AND ($2::text IS NULL OR so.status = $2)",
        so_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR so.order_no ILIKE $1 OR c.name ILIKE $1)
            AND ($2::text IS NULL OR so.status = $2)
         ORDER BY so.created_at DESC LIMIT $3 OFFSET $4",
        SO_SELECT,
        so_from()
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

pub async fn get_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_sales,
            user.permissions.view_all_data,
            user.permissions.manage_finished,
        ],
        "查看销售单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_order_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct SalesLineReq {
    pub style_id: Uuid,
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub demand_qty: Decimal,
    pub unit_price: Decimal,
}

#[derive(Deserialize)]
pub struct CreateOrderReq {
    pub customer_id: Uuid,
    pub remark: Option<String>,
    #[serde(default)]
    pub lines: Vec<SalesLineReq>,
}

pub async fn create_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateOrderReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "销售单管理")?;
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一行销售明细".into()));
    }
    for l in &req.lines {
        if l.demand_qty < Decimal::ZERO {
            return Err(AppError::BadRequest("需求数量不能为负".into()));
        }
    }

    let mut tx = state.db.begin().await?;
    let order_no = docno::next_no(&mut tx, "SO").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO sales_orders (order_no, customer_id, remark, created_by)
         VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(&order_no)
    .bind(req.customer_id)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for l in &req.lines {
        sqlx::query(
            "INSERT INTO sales_order_lines
             (sales_order_id, style_id, color_id, size_id, demand_qty, unit_price)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(l.style_id)
        .bind(l.color_id)
        .bind(l.size_id)
        .bind(l.demand_qty)
        .bind(l.unit_price)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "sales_order",
        Some(&id.to_string()),
        json!({ "order_no": order_no, "lines": req.lines.len() }),
    )
    .await?;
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
    let status: String = sqlx::query_scalar("SELECT status FROM sales_orders WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("销售单不存在".into()))?;
    if !from.contains(&status.as_str()) {
        return Err(AppError::Conflict(format!("当前状态 {status} 不允许该操作")));
    }
    sqlx::query("UPDATE sales_orders SET status = $2, updated_at = now(), version = version + 1 WHERE id = $1")
        .bind(id)
        .bind(to)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(user.account_id),
        "TRANSITION",
        "sales_order",
        Some(&id.to_string()),
        json!({ "from": status, "to": to }),
    )
    .await?;
    let data = load_order_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(data)
}

pub async fn confirm_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "销售单管理")?;
    Ok(Json(transition(&state, &user, id, &["DRAFT"], "CONFIRMED").await?))
}

pub async fn close_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "销售单管理")?;
    Ok(Json(transition(&state, &user, id, &["CONFIRMED"], "CLOSED").await?))
}

pub async fn cancel_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "销售单管理")?;
    Ok(Json(transition(&state, &user, id, &["DRAFT", "CONFIRMED"], "CANCELLED").await?))
}

// ============ 配货 ============

const AL_SELECT: &str = "jsonb_build_object(
    'id', a.id, 'allocation_no', a.allocation_no,
    'sales_order_id', a.sales_order_id, 'order_no', so.order_no, 'customer_name', c.name,
    'warehouse_id', a.warehouse_id, 'warehouse_name', w.name,
    'status', a.status, 'remark', a.remark, 'created_at', a.created_at, 'confirmed_at', a.confirmed_at
)";

const AL_LINES: &str = "jsonb_build_object('lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
    'id', al.id, 'allocation_line_id', al.id,
    'sales_order_line_id', al.sales_order_line_id,
    'style_id', sol.style_id, 'style_no', st.style_no, 'style_name', st.name,
    'color_name', col.name, 'size_name', sz.name,
    'allocated_qty', al.allocated_qty::text)
    ORDER BY st.style_no, col.name, sz.sort_order)
    FROM allocation_lines al
    JOIN sales_order_lines sol ON sol.id = al.sales_order_line_id
    JOIN styles st ON st.id = sol.style_id
    JOIN colors col ON col.id = sol.color_id
    JOIN sizes sz ON sz.id = sol.size_id
    WHERE al.allocation_id = a.id), '[]'::jsonb))";

fn al_from() -> &'static str {
    "FROM allocations a
     JOIN sales_orders so ON so.id = a.sales_order_id
     JOIN customers c ON c.id = so.customer_id
     JOIN warehouses w ON w.id = a.warehouse_id"
}

async fn load_allocation_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let row = sqlx::query(&format!(
        "SELECT ({}) || {} AS data {} WHERE a.id = $1",
        AL_SELECT,
        AL_LINES,
        al_from()
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::NotFound("配货单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

pub async fn list_allocations(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<OrderQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_sales,
            user.permissions.view_all_data,
            user.permissions.manage_finished,
        ],
        "查看配货单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR a.allocation_no ILIKE $1 OR so.order_no ILIKE $1)
            AND ($2::text IS NULL OR a.status = $2)",
        al_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR a.allocation_no ILIKE $1 OR so.order_no ILIKE $1)
            AND ($2::text IS NULL OR a.status = $2)
         ORDER BY a.created_at DESC LIMIT $3 OFFSET $4",
        AL_SELECT,
        al_from()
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

pub async fn get_allocation(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_sales,
            user.permissions.view_all_data,
            user.permissions.manage_finished,
        ],
        "查看配货单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_allocation_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct AllocationLineReq {
    pub sales_order_line_id: Uuid,
    pub allocated_qty: Decimal,
}

#[derive(Deserialize)]
pub struct CreateAllocationReq {
    pub sales_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub remark: Option<String>,
    #[serde(default)]
    pub lines: Vec<AllocationLineReq>,
}

pub async fn create_allocation(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateAllocationReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "配货管理")?;
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一行配货明细".into()));
    }
    for l in &req.lines {
        if l.allocated_qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("配货数量必须大于 0".into()));
        }
    }

    let mut tx = state.db.begin().await?;
    let so_status: String = sqlx::query_scalar("SELECT status FROM sales_orders WHERE id = $1")
        .bind(req.sales_order_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("销售单不存在".into()))?;
    if so_status != "CONFIRMED" {
        return Err(AppError::Conflict("仅已确认的销售单可配货".into()));
    }

    let allocation_no = docno::next_no(&mut tx, "AL").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO allocations (allocation_no, sales_order_id, warehouse_id, remark, created_by)
         VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(&allocation_no)
    .bind(req.sales_order_id)
    .bind(req.warehouse_id)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for l in &req.lines {
        sqlx::query(
            "INSERT INTO allocation_lines (allocation_id, sales_order_line_id, allocated_qty)
             VALUES ($1,$2,$3)",
        )
        .bind(id)
        .bind(l.sales_order_line_id)
        .bind(l.allocated_qty)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "allocation",
        Some(&id.to_string()),
        json!({ "allocation_no": allocation_no }),
    )
    .await?;
    let data = load_allocation_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn confirm_allocation(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "配货管理")?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE allocations SET status = 'CONFIRMED', confirmed_at = now()
         WHERE id = $1 AND status = 'DRAFT'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的配货单可确认".into()));
    }
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CONFIRM",
        "allocation",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_allocation_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn cancel_allocation(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "配货管理")?;
    let mut tx = state.db.begin().await?;
    let affected =
        sqlx::query("UPDATE allocations SET status = 'CANCELLED' WHERE id = $1 AND status = 'DRAFT'")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的配货单可作废".into()));
    }
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CANCEL",
        "allocation",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_allocation_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

// ============ 发货 ============

const SH_SELECT: &str = "jsonb_build_object(
    'id', sh.id, 'shipment_no', sh.shipment_no,
    'allocation_id', sh.allocation_id, 'allocation_no', a.allocation_no,
    'sales_order_id', a.sales_order_id, 'order_no', so.order_no, 'customer_name', c.name,
    'status', sh.status, 'remark', sh.remark, 'created_at', sh.created_at, 'posted_at', sh.posted_at
)";

const SH_LINES: &str = "jsonb_build_object('lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
    'id', sl.id, 'allocation_line_id', sl.allocation_line_id,
    'actual_style_id', sl.actual_style_id, 'style_no', st.style_no, 'style_name', st.name,
    'actual_color_id', sl.actual_color_id, 'color_name', col.name,
    'actual_size_id', sl.actual_size_id, 'size_name', sz.name,
    'actual_qty', sl.actual_qty::text, 'unit_price', sl.unit_price::text,
    'is_substitution', sl.is_substitution, 'substitution_reason', sl.substitution_reason,
    'customer_confirmed', sl.customer_confirmed)
    ORDER BY st.style_no, col.name, sz.sort_order)
    FROM shipment_lines sl
    JOIN styles st ON st.id = sl.actual_style_id
    JOIN colors col ON col.id = sl.actual_color_id
    JOIN sizes sz ON sz.id = sl.actual_size_id
    WHERE sl.shipment_id = sh.id), '[]'::jsonb))";

fn sh_from() -> &'static str {
    "FROM shipments sh
     JOIN allocations a ON a.id = sh.allocation_id
     JOIN sales_orders so ON so.id = a.sales_order_id
     JOIN customers c ON c.id = so.customer_id"
}

async fn load_shipment_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let row = sqlx::query(&format!(
        "SELECT ({}) || {} AS data {} WHERE sh.id = $1",
        SH_SELECT,
        SH_LINES,
        sh_from()
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::NotFound("发货单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

pub async fn list_shipments(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<OrderQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_sales,
            user.permissions.view_all_data,
            user.permissions.manage_finished,
        ],
        "查看发货单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR sh.shipment_no ILIKE $1 OR so.order_no ILIKE $1)
            AND ($2::text IS NULL OR sh.status = $2)",
        sh_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR sh.shipment_no ILIKE $1 OR so.order_no ILIKE $1)
            AND ($2::text IS NULL OR sh.status = $2)
         ORDER BY sh.created_at DESC LIMIT $3 OFFSET $4",
        SH_SELECT,
        sh_from()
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

pub async fn get_shipment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_sales,
            user.permissions.view_all_data,
            user.permissions.manage_finished,
        ],
        "查看发货单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_shipment_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct ShipmentLineReq {
    pub allocation_line_id: Uuid,
    pub actual_style_id: Uuid,
    pub actual_color_id: Uuid,
    pub actual_size_id: Uuid,
    pub actual_qty: Decimal,
    pub unit_price: Option<Decimal>,
    #[serde(default)]
    pub is_substitution: bool,
    pub substitution_reason: Option<String>,
    #[serde(default)]
    pub customer_confirmed: bool,
}

#[derive(Deserialize)]
pub struct CreateShipmentReq {
    pub allocation_id: Uuid,
    pub idempotency_key: Option<String>,
    pub remark: Option<String>,
    #[serde(default)]
    pub lines: Vec<ShipmentLineReq>,
}

pub async fn create_shipment(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateShipmentReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "发货管理")?;
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一行发货明细".into()));
    }

    let mut tx = state.db.begin().await?;

    // 幂等：同一提交人 + 幂等键，直接返回既有单据
    if let Some(key) = req.idempotency_key.as_deref() {
        if !key.trim().is_empty() {
            if let Some(existing_id) = sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM shipments WHERE created_by = $1 AND idempotency_key = $2",
            )
            .bind(user.account_id)
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?
            {
                let data = load_shipment_json(&mut tx, existing_id).await?;
                tx.commit().await?;
                return Ok(Json(data));
            }
        }
    }

    let alloc_status: String = sqlx::query_scalar("SELECT status FROM allocations WHERE id = $1")
        .bind(req.allocation_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("配货单不存在".into()))?;
    if alloc_status != "CONFIRMED" {
        return Err(AppError::Conflict("仅已确认的配货单可发货".into()));
    }

    let shipment_no = docno::next_no(&mut tx, "SH").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO shipments (shipment_no, allocation_id, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(&shipment_no)
    .bind(req.allocation_id)
    .bind(&req.remark)
    .bind(req.idempotency_key.as_deref())
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for l in &req.lines {
        if l.actual_qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("发货数量必须大于 0".into()));
        }
        let expected = sqlx::query_as::<_, (Uuid, Uuid, Uuid)>(
            "SELECT sol.style_id, sol.color_id, sol.size_id
             FROM allocation_lines al
             JOIN sales_order_lines sol ON sol.id = al.sales_order_line_id
             WHERE al.id = $1",
        )
        .bind(l.allocation_line_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::BadRequest("配货明细不存在".into()))?;
        let mismatch =
            expected.0 != l.actual_style_id || expected.1 != l.actual_color_id || expected.2 != l.actual_size_id;
        if mismatch
            && l.substitution_reason
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        {
            return Err(AppError::BadRequest("替代规格发货须填写替代原因".into()));
        }
        let is_substitution = l.is_substitution || mismatch;

        sqlx::query(
            "INSERT INTO shipment_lines
             (shipment_id, allocation_line_id, actual_style_id, actual_color_id, actual_size_id,
              actual_qty, unit_price, is_substitution, substitution_reason, customer_confirmed)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(l.allocation_line_id)
        .bind(l.actual_style_id)
        .bind(l.actual_color_id)
        .bind(l.actual_size_id)
        .bind(l.actual_qty)
        .bind(l.unit_price.unwrap_or(Decimal::ZERO))
        .bind(is_substitution)
        .bind(&l.substitution_reason)
        .bind(l.customer_confirmed)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "shipment",
        Some(&id.to_string()),
        json!({ "shipment_no": shipment_no }),
    )
    .await?;
    let data = load_shipment_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn post_shipment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "发货管理")?;
    let mut tx = state.db.begin().await?;

    let row = sqlx::query_as::<_, (String, Uuid)>(
        "SELECT status, allocation_id FROM shipments WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("发货单不存在".into()))?;
    let (status, allocation_id) = row;
    if status != "DRAFT" {
        return Err(AppError::Conflict("仅草稿状态可发货过账".into()));
    }

    let (warehouse_id, sales_order_id) = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT warehouse_id, sales_order_id FROM allocations WHERE id = $1",
    )
    .bind(allocation_id)
    .fetch_one(&mut *tx)
    .await?;
    let customer_id: Uuid = sqlx::query_scalar("SELECT customer_id FROM sales_orders WHERE id = $1")
        .bind(sales_order_id)
        .fetch_one(&mut *tx)
        .await?;

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, Decimal, Decimal)>(
        "SELECT allocation_line_id, actual_style_id, actual_color_id, actual_size_id, actual_qty, unit_price
         FROM shipment_lines WHERE shipment_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    if lines.is_empty() {
        return Err(AppError::BadRequest("发货单没有明细".into()));
    }

    let mut receivable_total = Decimal::ZERO;
    for (alloc_line_id, style_id, color_id, size_id, actual_qty, unit_price) in &lines {
        apply_finished_stock(
            &mut *tx,
            *style_id,
            *color_id,
            *size_id,
            warehouse_id,
            -*actual_qty,
            "SHIPMENT",
            Some(id),
            Some(user.account_id),
            None,
        )
        .await?;

        let sol_id: Uuid =
            sqlx::query_scalar("SELECT sales_order_line_id FROM allocation_lines WHERE id = $1")
                .bind(alloc_line_id)
                .fetch_one(&mut *tx)
                .await?;

        let effective_price = if *unit_price > Decimal::ZERO {
            *unit_price
        } else {
            sqlx::query_scalar::<_, Decimal>("SELECT unit_price FROM sales_order_lines WHERE id = $1")
                .bind(sol_id)
                .fetch_one(&mut *tx)
                .await?
        };

        sqlx::query("UPDATE sales_order_lines SET shipped_qty = shipped_qty + $2 WHERE id = $1")
            .bind(sol_id)
            .bind(*actual_qty)
            .execute(&mut *tx)
            .await?;

        receivable_total += *actual_qty * effective_price;
    }

    if receivable_total > Decimal::ZERO {
        let ar_no = docno::next_no(&mut tx, "AR").await?;
        sqlx::query(
            "INSERT INTO receivables
             (doc_no, customer_id, source_type, source_id, amount, status, created_by)
             VALUES ($1,$2,'SHIPMENT',$3,$4,'OPEN',$5)",
        )
        .bind(&ar_no)
        .bind(customer_id)
        .bind(id)
        .bind(receivable_total)
        .bind(user.account_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE shipments SET status = 'POSTED', posted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "POST",
        "shipment",
        Some(&id.to_string()),
        json!({ "receivable": receivable_total.to_string() }),
    )
    .await?;
    let data = load_shipment_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn cancel_shipment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_sales, "发货管理")?;
    let mut tx = state.db.begin().await?;
    let affected =
        sqlx::query("UPDATE shipments SET status = 'CANCELLED' WHERE id = $1 AND status = 'DRAFT'")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的发货单可作废".into()));
    }
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CANCEL",
        "shipment",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_shipment_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

#[derive(Deserialize)]
pub struct BoardQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
}

pub async fn fulfillment_board(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<BoardQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_sales,
            user.permissions.view_all_data,
            user.permissions.manage_finished,
        ],
        "查看履约看板",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();
    let (limit, offset) = pq.limit_offset();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*)
         FROM sales_order_lines sol
         JOIN sales_orders so ON so.id = sol.sales_order_id
         JOIN customers c ON c.id = so.customer_id
         JOIN styles st ON st.id = sol.style_id
         WHERE so.status = 'CONFIRMED'
           AND ($1::text IS NULL OR so.order_no ILIKE $1 OR c.name ILIKE $1
                OR st.style_no ILIKE $1 OR st.name ILIKE $1)",
    )
    .bind(&kw)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'sales_order_id', so.id, 'order_no', so.order_no, 'customer_name', c.name,
            'style_name', st.name, 'color_name', col.name, 'size_name', sz.name,
            'demand_qty', sol.demand_qty::text,
            'allocated_qty', (SELECT COALESCE(SUM(al.allocated_qty), 0)::text
                              FROM allocation_lines al WHERE al.sales_order_line_id = sol.id),
            'shipped_qty', sol.shipped_qty::text,
            'remaining_qty', (sol.demand_qty - sol.shipped_qty)::text
         ) AS data
         FROM sales_order_lines sol
         JOIN sales_orders so ON so.id = sol.sales_order_id
         JOIN customers c ON c.id = so.customer_id
         JOIN styles st ON st.id = sol.style_id
         JOIN colors col ON col.id = sol.color_id
         JOIN sizes sz ON sz.id = sol.size_id
         WHERE so.status = 'CONFIRMED'
           AND ($1::text IS NULL OR so.order_no ILIKE $1 OR c.name ILIKE $1
                OR st.style_no ILIKE $1 OR st.name ILIKE $1)
         ORDER BY so.order_no, st.style_no, col.name, sz.sort_order
         LIMIT $2 OFFSET $3",
    )
    .bind(&kw)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;

    let items: Vec<Value> = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sales-orders", get(list_orders).post(create_order))
        .route("/sales-orders/:id", get(get_order))
        .route("/sales-orders/:id/confirm", post(confirm_order))
        .route("/sales-orders/:id/close", post(close_order))
        .route("/sales-orders/:id/cancel", post(cancel_order))
        .route("/allocations", get(list_allocations).post(create_allocation))
        .route("/allocations/:id", get(get_allocation))
        .route("/allocations/:id/confirm", post(confirm_allocation))
        .route("/allocations/:id/cancel", post(cancel_allocation))
        .route("/shipments", get(list_shipments).post(create_shipment))
        .route("/shipments/:id", get(get_shipment))
        .route("/shipments/:id/post", post(post_shipment))
        .route("/shipments/:id/cancel", post(cancel_shipment))
        .route("/fulfillment-board", get(fulfillment_board))
}
