use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audit;
use crate::auth::AuthUser;
use crate::error::{conflict, forbidden, not_found, unprocessable, AppResult};
use crate::modules::inventory::finished_move;
use crate::modules::purchase::insert_candidate;
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{gen_no, now_beijing};

// ---------------------------------------------------------------------------
// 销售订单（款号 × 颜色 × 尺码矩阵，后端按独立规格明细行保存）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SalesOrderRow {
    pub id: Uuid,
    pub order_no: String,
    pub customer_id: Uuid,
    pub customer_code_snapshot: String,
    pub customer_name_snapshot: String,
    pub status: String,
    pub remark: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SalesLineRow {
    pub id: Uuid,
    pub style_id: Uuid,
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub style_no_snapshot: String,
    pub color_name_snapshot: String,
    pub size_name_snapshot: String,
    pub demand_qty: i32,
    #[serde(with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
    pub allocated_qty: i32,
    pub shipped_qty: i32,
}

#[derive(Debug, Serialize)]
pub struct SalesOrderDetail {
    #[serde(flatten)]
    pub order: SalesOrderRow,
    pub lines: Vec<SalesLineRow>,
}

const SO_COLS: &str = "id, order_no, customer_id, customer_code_snapshot, customer_name_snapshot, status, remark, version, created_at";
const SOL_COLS: &str = "id, style_id, color_id, size_id, style_no_snapshot, color_name_snapshot, size_name_snapshot, demand_qty, unit_price, allocated_qty, shipped_qty";

#[derive(Debug, Deserialize)]
pub struct SalesLineInput {
    pub style_id: Uuid,
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub demand_qty: i32,
    #[serde(with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreateSalesOrderReq {
    pub customer_id: Uuid,
    pub remark: Option<String>,
    pub lines: Vec<SalesLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct VersionReq {
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct ListSalesQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub customer_id: Option<Uuid>,
}

pub fn require_sales_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.sales_write {
        Ok(())
    } else {
        Err(forbidden("无权操作销售"))
    }
}

async fn load_order_detail(pool: &sqlx::PgPool, id: Uuid) -> AppResult<SalesOrderDetail> {
    let sql = format!("SELECT {SO_COLS} FROM sales_orders WHERE id=$1");
    let order = sqlx::query_as::<_, SalesOrderRow>(&sql)
        .bind(id).fetch_optional(pool).await?.ok_or_else(|| not_found("销售订单不存在"))?;
    let lsql = format!("SELECT {SOL_COLS} FROM sales_order_lines WHERE sales_order_id=$1 ORDER BY style_no_snapshot, color_name_snapshot, size_name_snapshot, id");
    let lines = sqlx::query_as::<_, SalesLineRow>(&lsql).bind(id).fetch_all(pool).await?;
    Ok(SalesOrderDetail { order, lines })
}

pub async fn list_orders(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListSalesQuery>,
) -> AppResult<Json<Page<SalesOrderRow>>> {
    require_sales_write(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sales_orders WHERE ($1::text IS NULL OR status=$1) AND ($2::uuid IS NULL OR customer_id=$2)",
    ).bind(q.status.as_deref()).bind(q.customer_id).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {SO_COLS} FROM sales_orders WHERE ($1::text IS NULL OR status=$1) AND ($2::uuid IS NULL OR customer_id=$2)
         ORDER BY created_at DESC, id LIMIT $3 OFFSET $4"
    );
    let items = sqlx::query_as::<_, SalesOrderRow>(&sql)
        .bind(q.status.as_deref()).bind(q.customer_id).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn get_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<SalesOrderDetail>> {
    require_sales_write(&user)?;
    Ok(Json(load_order_detail(&state.db, id).await?))
}

pub async fn create_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateSalesOrderReq>,
) -> AppResult<Json<SalesOrderDetail>> {
    require_sales_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("销售订单明细不能为空"));
    }
    let cust = sqlx::query_as::<_, (String, String, bool)>(
        "SELECT code, name, is_active FROM customers WHERE id=$1",
    ).bind(req.customer_id).fetch_optional(&state.db).await?.ok_or_else(|| not_found("客户不存在"))?;
    if !cust.2 {
        return Err(unprocessable("客户已停用，不能用于新销售订单"));
    }

    let id = Uuid::new_v4();
    let order_no = gen_no("SD");
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO sales_orders (id, order_no, customer_id, customer_code_snapshot, customer_name_snapshot, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    ).bind(id).bind(&order_no).bind(req.customer_id).bind(&cust.0).bind(&cust.1)
     .bind(req.remark.as_deref().unwrap_or("")).bind(user.account_id()).execute(&mut *tx).await?;

    for l in &req.lines {
        if l.demand_qty <= 0 {
            return Err(unprocessable("需求数量必须为正整数"));
        }
        if l.unit_price < Decimal::ZERO {
            return Err(unprocessable("销售单价不能为负"));
        }
        let style = sqlx::query_as::<_, (String, bool)>("SELECT code, is_active FROM styles WHERE id=$1")
            .bind(l.style_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("款号不存在"))?;
        if !style.1 { return Err(unprocessable("款号已停用，不能用于新单")); }
        let color = sqlx::query_as::<_, (String, bool)>("SELECT name, is_active FROM colors WHERE id=$1")
            .bind(l.color_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("颜色不存在"))?;
        if !color.1 { return Err(unprocessable("颜色已停用，不能用于新单")); }
        let size = sqlx::query_as::<_, (String, bool)>("SELECT name, is_active FROM sizes WHERE id=$1")
            .bind(l.size_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("尺码不存在"))?;
        if !size.1 { return Err(unprocessable("尺码已停用，不能用于新单")); }

        sqlx::query(
            "INSERT INTO sales_order_lines
             (sales_order_id, style_id, color_id, size_id, style_no_snapshot, color_name_snapshot, size_name_snapshot, demand_qty, unit_price)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
             ON CONFLICT (sales_order_id, style_id, color_id, size_id) DO NOTHING",
        ).bind(id).bind(l.style_id).bind(l.color_id).bind(l.size_id)
         .bind(&style.0).bind(&color.0).bind(&size.0).bind(l.demand_qty).bind(l.unit_price)
         .execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_SALES_ORDER",
        "sales_orders", Some(id.to_string()), None, Some(serde_json::json!({"order_no": order_no})), None).await?;
    tx.commit().await?;
    Ok(Json(load_order_detail(&state.db, id).await?))
}

pub async fn confirm_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<VersionReq>,
) -> AppResult<Json<SalesOrderDetail>> {
    require_sales_write(&user)?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE sales_orders SET status='CONFIRMED', confirmed_at=now(), version=version+1, updated_at=now()
         WHERE id=$1 AND version=$2 AND status='DRAFT'",
    ).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("销售订单状态已变化，无法确认"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CONFIRM_SALES_ORDER",
        "sales_orders", Some(id.to_string()), None, Some(serde_json::json!({"status":"CONFIRMED"})), None).await?;
    tx.commit().await?;
    Ok(Json(load_order_detail(&state.db, id).await?))
}

pub async fn close_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<VersionReq>,
) -> AppResult<Json<SalesOrderDetail>> {
    require_sales_write(&user)?;
    let mut tx = state.db.begin().await?;
    // 关闭前须无有效未发配货
    let has_open_allocation: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM allocations a JOIN allocation_lines al ON al.allocation_id=a.id
            WHERE a.sales_order_id=$1 AND a.status='CONFIRMED'
              AND (al.allocated_qty - al.shipped_qty - al.cancelled_qty) > 0)",
    ).bind(id).fetch_one(&mut *tx).await?;
    if has_open_allocation {
        return Err(unprocessable("存在有效未发配货，不能关闭订单"));
    }
    let affected = sqlx::query(
        "UPDATE sales_orders SET status='CLOSED', closed_at=now(), version=version+1, updated_at=now()
         WHERE id=$1 AND version=$2 AND status='CONFIRMED'",
    ).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("销售订单状态已变化，无法关闭"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CLOSE_SALES_ORDER",
        "sales_orders", Some(id.to_string()), None, Some(serde_json::json!({"status":"CLOSED"})), None).await?;
    tx.commit().await?;
    Ok(Json(load_order_detail(&state.db, id).await?))
}

// ---------------------------------------------------------------------------
// 可用量：成品实物结存 - 有效配货未发预留
// ---------------------------------------------------------------------------

async fn available_qty(
    conn: &mut sqlx::PgConnection,
    warehouse_id: Uuid,
    style_id: Uuid,
    color_id: Uuid,
    size_id: Uuid,
) -> AppResult<i32> {
    let physical: i32 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT qty FROM finished_stocks WHERE warehouse_id=$1 AND style_id=$2 AND color_id=$3 AND size_id=$4),0)",
    ).bind(warehouse_id).bind(style_id).bind(color_id).bind(size_id).fetch_one(&mut *conn).await?;
    let reserved: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(al.allocated_qty - al.shipped_qty - al.cancelled_qty),0)
         FROM allocation_lines al JOIN allocations a ON a.id = al.allocation_id
         WHERE a.status='CONFIRMED' AND a.warehouse_id=$1
           AND al.style_id=$2 AND al.color_id=$3 AND al.size_id=$4",
    ).bind(warehouse_id).bind(style_id).bind(color_id).bind(size_id).fetch_one(&mut *conn).await?;
    Ok(physical - reserved as i32)
}

// ---------------------------------------------------------------------------
// 配货（草稿不占库存；确认后形成软预留）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AllocationRow {
    pub id: Uuid,
    pub allocation_no: String,
    pub sales_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub status: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const ALLOC_COLS: &str = "id, allocation_no, sales_order_id, warehouse_id, status, version, created_at";

#[derive(Debug, Deserialize)]
pub struct AllocationLineInput {
    pub sales_order_line_id: Uuid,
    pub allocated_qty: i32,
}

#[derive(Debug, Deserialize)]
pub struct CreateAllocationReq {
    pub sales_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub remark: Option<String>,
    pub lines: Vec<AllocationLineInput>,
}

pub async fn create_allocation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateAllocationReq>,
) -> AppResult<Json<AllocationRow>> {
    require_sales_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("配货明细不能为空"));
    }
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM sales_orders WHERE id=$1")
        .bind(req.sales_order_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("销售订单不存在"))?;
    if status != "CONFIRMED" {
        return Err(unprocessable("仅已确认且未关闭的销售订单可配货"));
    }
    let wh_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM warehouses WHERE id=$1 AND is_active)")
        .bind(req.warehouse_id).fetch_one(&mut *tx).await?;
    if !wh_ok {
        return Err(unprocessable("仓库不存在或已停用"));
    }

    let id = Uuid::new_v4();
    let allocation_no = gen_no("AL");
    sqlx::query(
        "INSERT INTO allocations (id, allocation_no, sales_order_id, warehouse_id, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6)",
    ).bind(id).bind(&allocation_no).bind(req.sales_order_id).bind(req.warehouse_id)
     .bind(req.remark.as_deref().unwrap_or("")).bind(user.account_id()).execute(&mut *tx).await?;

    for l in &req.lines {
        if l.allocated_qty <= 0 {
            return Err(unprocessable("配货数量必须为正整数"));
        }
        let ol = sqlx::query_as::<_, (Uuid, Uuid, Uuid)>(
            "SELECT style_id, color_id, size_id FROM sales_order_lines WHERE id=$1 AND sales_order_id=$2",
        ).bind(l.sales_order_line_id).bind(req.sales_order_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("销售订单明细不存在"))?;
        sqlx::query(
            "INSERT INTO allocation_lines (allocation_id, sales_order_line_id, style_id, color_id, size_id, allocated_qty)
             VALUES ($1,$2,$3,$4,$5,$6)",
        ).bind(id).bind(l.sales_order_line_id).bind(ol.0).bind(ol.1).bind(ol.2).bind(l.allocated_qty)
         .execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_ALLOCATION",
        "allocations", Some(id.to_string()), None, Some(serde_json::json!({"allocation_no": allocation_no})), None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {ALLOC_COLS} FROM allocations WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, AllocationRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

/// 配货确认：检查订单剩余需求及仓库可用量，形成软预留（不改变实物库存）。
pub async fn confirm_allocation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<AllocationRow>> {
    require_sales_write(&user)?;
    let mut tx = state.db.begin().await?;
    let a = sqlx::query_as::<_, (String, Uuid, Uuid, String)>(
        "SELECT allocation_no, sales_order_id, warehouse_id, status FROM allocations WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("配货单不存在"))?;
    if a.3 != "DRAFT" {
        return Err(unprocessable("配货单已确认或已取消"));
    }
    let (warehouse_id, order_id) = (a.2, a.1);
    let order_status: String = sqlx::query_scalar("SELECT status FROM sales_orders WHERE id=$1 FOR UPDATE")
        .bind(order_id).fetch_one(&mut *tx).await?;
    if order_status != "CONFIRMED" {
        return Err(unprocessable("仅已确认且未关闭的销售订单可配货"));
    }

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, i32)>(
        "SELECT sales_order_line_id, style_id, color_id, size_id, allocated_qty FROM allocation_lines WHERE allocation_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;

    for (order_line_id, style_id, color_id, size_id, alloc_qty) in &lines {
        let (demand, allocated): (i32, i32) = sqlx::query_as(
            "SELECT demand_qty, allocated_qty FROM sales_order_lines WHERE id=$1 FOR UPDATE",
        ).bind(order_line_id).fetch_one(&mut *tx).await?;
        if allocated + alloc_qty > demand {
            return Err(unprocessable("配货数量超过订单剩余需求"));
        }
        let avail = available_qty(&mut tx, warehouse_id, *style_id, *color_id, *size_id).await?;
        if alloc_qty > &avail {
            return Err(unprocessable("配货数量超过仓库可用量"));
        }
        sqlx::query("UPDATE sales_order_lines SET allocated_qty=allocated_qty+$1, version=version+1 WHERE id=$2")
            .bind(alloc_qty).bind(order_line_id).execute(&mut *tx).await?;
    }

    sqlx::query("UPDATE allocations SET status='CONFIRMED', confirmed_at=now(), version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CONFIRM_ALLOCATION",
        "allocations", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {ALLOC_COLS} FROM allocations WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, AllocationRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

/// 取消配货：释放未发数量（部分发货后可取消剩余配货量）。
pub async fn cancel_allocation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<AllocationRow>> {
    require_sales_write(&user)?;
    let mut tx = state.db.begin().await?;
    let a = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT sales_order_id, status FROM allocations WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("配货单不存在"))?;
    if a.1 == "CANCELLED" {
        return Err(unprocessable("配货单已取消"));
    }
    let lines = sqlx::query_as::<_, (Uuid, Uuid, i32, i32, i32)>(
        "SELECT id, sales_order_line_id, allocated_qty, shipped_qty, cancelled_qty FROM allocation_lines WHERE allocation_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;
    for (line_id, order_line_id, allocated, shipped, cancelled) in &lines {
        let unshipped = allocated - shipped - cancelled;
        if unshipped <= 0 {
            continue;
        }
        sqlx::query("UPDATE allocation_lines SET cancelled_qty=cancelled_qty+$1 WHERE id=$2")
            .bind(unshipped).bind(line_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE sales_order_lines SET allocated_qty=GREATEST(0, allocated_qty-$1), version=version+1 WHERE id=$2")
            .bind(unshipped).bind(order_line_id).execute(&mut *tx).await?;
    }
    sqlx::query("UPDATE allocations SET status='CANCELLED', cancelled_at=now(), version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CANCEL_ALLOCATION",
        "allocations", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {ALLOC_COLS} FROM allocations WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, AllocationRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

// ---------------------------------------------------------------------------
// 发货（支持分批发货与替代规格发货）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ShipmentRow {
    pub id: Uuid,
    pub shipment_no: String,
    pub allocation_id: Uuid,
    pub sales_order_id: Uuid,
    pub customer_id: Uuid,
    pub warehouse_id: Uuid,
    pub status: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const SHIPMENT_COLS: &str = "id, shipment_no, allocation_id, sales_order_id, customer_id, warehouse_id, status, version, created_at";

#[derive(Debug, Deserialize)]
pub struct ShipmentLineInput {
    pub allocation_line_id: Uuid,
    /// 实际发货规格（可与原需求规格不同，即替代发货）
    pub actual_style_id: Uuid,
    pub actual_color_id: Uuid,
    pub actual_size_id: Uuid,
    pub actual_qty: i32,
    #[serde(default)]
    pub unit_price: Option<Decimal>,
    #[serde(default)]
    pub is_substitution: bool,
    pub substitution_reason: Option<String>,
    pub customer_confirmed: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateShipmentReq {
    pub allocation_id: Uuid,
    pub idempotency_key: Option<String>,
    pub remark: Option<String>,
    pub lines: Vec<ShipmentLineInput>,
}

pub async fn create_shipment(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateShipmentReq>,
) -> AppResult<Json<ShipmentRow>> {
    require_sales_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("发货明细不能为空"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM shipments WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let sql = format!("SELECT {SHIPMENT_COLS} FROM shipments WHERE id=$1");
            return Ok(Json(sqlx::query_as::<_, ShipmentRow>(&sql).bind(id).fetch_one(&state.db).await?));
        }
    }

    let a = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, String)>(
        "SELECT sales_order_id, customer_id, warehouse_id, id, status FROM allocations WHERE id=$1",
    ).bind(req.allocation_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("配货单不存在"))?;
    if a.4 != "CONFIRMED" {
        return Err(unprocessable("仅已确认的配货可发货"));
    }
    let (order_id, customer_id, warehouse_id) = (a.0, a.1, a.2);

    let id = Uuid::new_v4();
    let shipment_no = gen_no("SH");
    sqlx::query(
        "INSERT INTO shipments (id, shipment_no, allocation_id, sales_order_id, customer_id, warehouse_id, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    ).bind(id).bind(&shipment_no).bind(req.allocation_id).bind(order_id).bind(customer_id).bind(warehouse_id)
     .bind(req.remark.as_deref().unwrap_or("")).bind(req.idempotency_key.as_deref()).bind(user.account_id())
     .execute(&mut *tx).await?;

    for l in &req.lines {
        if l.actual_qty <= 0 {
            return Err(unprocessable("实际发货数量必须为正整数"));
        }
        let original_order_line_id: Uuid = sqlx::query_scalar(
            "SELECT sales_order_line_id FROM allocation_lines WHERE id=$1 AND allocation_id=$2",
        ).bind(l.allocation_line_id).bind(req.allocation_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("配货明细不存在"))?;

        // 原需求规格快照
        let orig = sqlx::query_as::<_, (String, String, String, Decimal)>(
            "SELECT style_no_snapshot, color_name_snapshot, size_name_snapshot, unit_price
             FROM sales_order_lines WHERE id=$1",
        ).bind(original_order_line_id).fetch_one(&mut *tx).await?;

        // 实际发货规格快照
        let ast = sqlx::query_as::<_, (String, String, String)>(
            "SELECT s.code, c.name, sz.name FROM styles s, colors c, sizes sz
             WHERE s.id=$1 AND c.id=$2 AND sz.id=$3",
        ).bind(l.actual_style_id).bind(l.actual_color_id).bind(l.actual_size_id)
         .fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("实际发货规格不存在"))?;

        let unit_price = l.unit_price.unwrap_or(orig.3);
        if l.is_substitution
            && (l.substitution_reason.as_deref().map(str::trim).unwrap_or("").is_empty()
                || l.customer_confirmed.as_deref().map(str::trim).unwrap_or("").is_empty())
        {
            return Err(unprocessable("替代发货必须填写替代原因及客户确认信息"));
        }

        sqlx::query(
            "INSERT INTO shipment_lines
             (shipment_id, allocation_line_id, original_sales_order_line_id,
              original_style_no_snapshot, original_color_name_snapshot, original_size_name_snapshot,
              actual_style_id, actual_color_id, actual_size_id,
              actual_style_no_snapshot, actual_color_name_snapshot, actual_size_name_snapshot,
              actual_qty, unit_price, is_substitution, substitution_reason, customer_confirmed)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)",
        ).bind(id).bind(l.allocation_line_id).bind(original_order_line_id)
         .bind(&orig.0).bind(&orig.1).bind(&orig.2)
         .bind(l.actual_style_id).bind(l.actual_color_id).bind(l.actual_size_id)
         .bind(&ast.0).bind(&ast.1).bind(&ast.2)
         .bind(l.actual_qty).bind(unit_price).bind(l.is_substitution)
         .bind(l.substitution_reason.as_deref().unwrap_or("")).bind(l.customer_confirmed.as_deref().unwrap_or(""))
         .execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_SHIPMENT",
        "shipments", Some(id.to_string()), None, Some(serde_json::json!({"shipment_no": shipment_no})), None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {SHIPMENT_COLS} FROM shipments WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, ShipmentRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

/// 发货过账：按实际发货明细扣减成品库存并释放对应预留，生成销售应收候选。
pub async fn post_shipment(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<ShipmentRow>> {
    require_sales_write(&user)?;
    let mut tx = state.db.begin().await?;
    let s = sqlx::query_as::<_, (String, Uuid, Uuid, Uuid, Uuid, String)>(
        "SELECT shipment_no, allocation_id, sales_order_id, customer_id, warehouse_id, status
         FROM shipments WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("发货单不存在"))?;
    if s.5 != "DRAFT" {
        return Err(unprocessable("发货单已过账"));
    }
    let (shipment_no, allocation_id, order_id, customer_id, warehouse_id) = (s.0.clone(), s.1, s.2, s.3, s.4);

    let alloc_status: String = sqlx::query_scalar("SELECT status FROM allocations WHERE id=$1")
        .bind(allocation_id).fetch_one(&mut *tx).await?;
    if alloc_status != "CONFIRMED" {
        return Err(unprocessable("关联配货状态无效"));
    }
    let order_status: String = sqlx::query_scalar("SELECT status FROM sales_orders WHERE id=$1 FOR UPDATE")
        .bind(order_id).fetch_one(&mut *tx).await?;
    if order_status == "DRAFT" {
        return Err(unprocessable("销售订单尚未确认"));
    }

    let partner_name: String = sqlx::query_scalar("SELECT customer_name_snapshot FROM sales_orders WHERE id=$1")
        .bind(order_id).fetch_one(&mut *tx).await?;
    let biz_date: NaiveDate = now_beijing().date_naive();

    let detailed = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, Uuid, Uuid, i32, Decimal)>(
        "SELECT id, allocation_line_id, original_sales_order_line_id, actual_style_id, actual_color_id, actual_size_id, actual_qty, unit_price
         FROM shipment_lines WHERE shipment_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;
    if detailed.is_empty() {
        return Err(unprocessable("发货单无明细"));
    }

    for (line_id, alloc_line_id, order_line_id, ast_style, ast_color, ast_size, qty, unit_price) in &detailed {
        // 订单原需求待履约量校验
        let (demand, shipped): (i32, i32) = sqlx::query_as(
            "SELECT demand_qty, shipped_qty FROM sales_order_lines WHERE id=$1 FOR UPDATE",
        ).bind(order_line_id).fetch_one(&mut *tx).await?;
        if shipped + qty > demand {
            return Err(unprocessable("发货数量超过订单待履约量"));
        }
        // 配货预留校验
        let (allocated, al_shipped, cancelled): (i32, i32, i32) = sqlx::query_as(
            "SELECT allocated_qty, shipped_qty, cancelled_qty FROM allocation_lines WHERE id=$1 FOR UPDATE",
        ).bind(alloc_line_id).fetch_one(&mut *tx).await?;
        if al_shipped + qty > allocated - cancelled {
            return Err(unprocessable("发货数量超过配货未发预留量"));
        }
        // 按实际发货规格扣减成品库存（同时校验实际结存）
        finished_move(&mut tx, warehouse_id, *ast_style, *ast_color, *ast_size, "OUT", *qty,
            "SHIPMENT", Some(id), &shipment_no, "", user.account_id()).await?;

        sqlx::query("UPDATE allocation_lines SET shipped_qty=shipped_qty+$1 WHERE id=$2")
            .bind(qty).bind(alloc_line_id).execute(&mut *tx).await?;
        sqlx::query("UPDATE sales_order_lines SET shipped_qty=shipped_qty+$1, version=version+1 WHERE id=$2")
            .bind(qty).bind(order_line_id).execute(&mut *tx).await?;

        // 销售应收候选（按实际发货数量 × 冻结/约定单价）
        let amount = Decimal::from(*qty) * *unit_price;
        insert_candidate(&mut tx, "SALES_RECEIVABLE", "SALES_SHIPMENT", Some(id), &shipment_no,
            Some(*line_id), "CUSTOMER", Some(customer_id), &partner_name, biz_date,
            Decimal::from(*qty), *unit_price, amount).await?;
    }

    sqlx::query("UPDATE shipments SET status='POSTED', posted_at=now(), version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE allocations SET updated_at=now() WHERE id=$1").bind(allocation_id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_SHIPMENT",
        "shipments", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {SHIPMENT_COLS} FROM shipments WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, ShipmentRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

// ---------------------------------------------------------------------------
// 履约看板（只读，分页）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct FulfillmentRow {
    pub sales_order_id: Uuid,
    pub order_no: String,
    pub customer_name_snapshot: String,
    pub style_no_snapshot: String,
    pub color_name_snapshot: String,
    pub size_name_snapshot: String,
    pub demand_qty: i32,
    pub allocated_qty: i32,
    pub shipped_qty: i32,
    pub unshipped_qty: i32,
}

pub async fn fulfillment_board(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListSalesQuery>,
) -> AppResult<Json<Page<FulfillmentRow>>> {
    require_sales_write(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sales_order_lines sol JOIN sales_orders so ON so.id=sol.sales_order_id
         WHERE ($1::uuid IS NULL OR so.customer_id=$1)",
    ).bind(q.customer_id).fetch_one(&state.db).await?;
    let items = sqlx::query_as::<_, FulfillmentRow>(
        "SELECT so.id AS sales_order_id, so.order_no, so.customer_name_snapshot,
                sol.style_no_snapshot, sol.color_name_snapshot, sol.size_name_snapshot,
                sol.demand_qty, sol.allocated_qty, sol.shipped_qty,
                GREATEST(0, sol.demand_qty - sol.shipped_qty) AS unshipped_qty
         FROM sales_order_lines sol JOIN sales_orders so ON so.id=sol.sales_order_id
         WHERE ($1::uuid IS NULL OR so.customer_id=$1)
         ORDER BY so.created_at DESC, so.id, sol.id LIMIT $2 OFFSET $3",
    ).bind(q.customer_id).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sales-orders", get(list_orders).post(create_order))
        .route("/sales-orders/:id", get(get_order))
        .route("/sales-orders/:id/confirm", post(confirm_order))
        .route("/sales-orders/:id/close", post(close_order))
        .route("/allocations", post(create_allocation))
        .route("/allocations/:id/confirm", post(confirm_allocation))
        .route("/allocations/:id/cancel", post(cancel_allocation))
        .route("/shipments", post(create_shipment))
        .route("/shipments/:id/post", post(post_shipment))
        .route("/fulfillment-board", get(fulfillment_board))
}
