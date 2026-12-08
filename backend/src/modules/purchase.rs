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

const PO_SELECT: &str = "jsonb_build_object(
    'id', po.id, 'order_no', po.order_no,
    'supplier_id', po.supplier_id, 'supplier_name', s.name,
    'status', po.status, 'remark', po.remark, 'version', po.version,
    'created_at', po.created_at, 'updated_at', po.updated_at
)";

fn po_from() -> &'static str {
    "FROM purchase_orders po JOIN suppliers s ON s.id = po.supplier_id"
}

async fn load_purchase_order_json(exec: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let sql = format!(
        "SELECT ({}) || jsonb_build_object(
            'lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
                'id', pol.id, 'material_id', pol.material_id,
                'material_code', m.code, 'material_name', m.name,
                'order_qty', pol.order_qty::text, 'unit_price', pol.unit_price::text,
                'received_qty', pol.received_qty::text)
                ORDER BY m.code) FROM purchase_order_lines pol
                JOIN materials m ON m.id = pol.material_id
                WHERE pol.purchase_order_id = po.id), '[]'::jsonb)
         ) AS data {} WHERE po.id = $1",
        PO_SELECT,
        po_from()
    );
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(exec)
        .await?
        .ok_or_else(|| AppError::NotFound("采购单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

#[derive(Deserialize)]
pub struct PoQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
}

pub async fn list_purchase_orders(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<PoQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_purchase,
            user.permissions.view_all_data,
            user.permissions.manage_inventory,
        ],
        "查看采购单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR po.order_no ILIKE $1 OR s.name ILIKE $1)
            AND ($2::text IS NULL OR po.status = $2)",
        po_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR po.order_no ILIKE $1 OR s.name ILIKE $1)
            AND ($2::text IS NULL OR po.status = $2)
         ORDER BY po.created_at DESC LIMIT $3 OFFSET $4",
        PO_SELECT,
        po_from()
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

pub async fn get_purchase_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_purchase,
            user.permissions.view_all_data,
            user.permissions.manage_inventory,
        ],
        "查看采购单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_purchase_order_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct PoLineReq {
    pub material_id: Uuid,
    pub order_qty: Decimal,
    pub unit_price: Decimal,
}

#[derive(Deserialize)]
pub struct CreatePoReq {
    pub supplier_id: Uuid,
    pub remark: Option<String>,
    pub lines: Vec<PoLineReq>,
}

pub async fn create_purchase_order(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreatePoReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一条采购明细".into()));
    }
    for line in &req.lines {
        if line.order_qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("采购数量必须大于 0".into()));
        }
    }

    let mut tx = state.db.begin().await?;
    let order_no = docno::next_no(&mut tx, "PUR").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_orders (order_no, supplier_id, remark, created_by)
         VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(&order_no)
    .bind(req.supplier_id)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for line in &req.lines {
        sqlx::query(
            "INSERT INTO purchase_order_lines (purchase_order_id, material_id, order_qty, unit_price)
             VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(line.material_id)
        .bind(line.order_qty)
        .bind(line.unit_price)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "purchase_order",
        Some(&id.to_string()),
        json!({ "order_no": order_no }),
    )
    .await?;
    let data = load_purchase_order_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

async fn transition_po(state: &AppState, user: &CurrentUser, id: Uuid, from: &[&str], to: &str) -> AppResult<Value> {
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM purchase_orders WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("采购单不存在".into()))?;
    if !from.contains(&status.as_str()) {
        return Err(AppError::Conflict(format!("当前状态 {status} 不允许该操作")));
    }
    sqlx::query("UPDATE purchase_orders SET status = $2, updated_at = now(), version = version + 1 WHERE id = $1")
        .bind(id)
        .bind(to)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(user.account_id),
        "TRANSITION",
        "purchase_order",
        Some(&id.to_string()),
        json!({ "from": status, "to": to }),
    )
    .await?;
    let data = load_purchase_order_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(data)
}

pub async fn confirm_purchase_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    Ok(Json(transition_po(&state, &user, id, &["DRAFT"], "CONFIRMED").await?))
}

pub async fn close_purchase_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    Ok(Json(transition_po(&state, &user, id, &["CONFIRMED"], "CLOSED").await?))
}

pub async fn cancel_purchase_order(State(state): State<AppState>, user: CurrentUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    Ok(Json(transition_po(&state, &user, id, &["DRAFT", "CONFIRMED"], "CANCELLED").await?))
}

const RECEIPT_SELECT: &str = "jsonb_build_object(
    'id', r.id, 'receipt_no', r.receipt_no,
    'purchase_order_id', r.purchase_order_id, 'order_no', po.order_no,
    'warehouse_id', r.warehouse_id, 'warehouse_name', w.name,
    'status', r.status, 'remark', r.remark, 'idempotency_key', r.idempotency_key,
    'created_at', r.created_at, 'posted_at', r.posted_at
)";

fn receipt_from() -> &'static str {
    "FROM purchase_receipts r
     JOIN purchase_orders po ON po.id = r.purchase_order_id
     JOIN warehouses w ON w.id = r.warehouse_id"
}

async fn load_receipt_json(exec: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let sql = format!(
        "SELECT ({}) || jsonb_build_object(
            'lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
                'id', prl.id, 'purchase_order_line_id', prl.purchase_order_line_id,
                'material_id', pol.material_id, 'material_code', m.code, 'material_name', m.name,
                'qty', prl.qty::text)
                ORDER BY m.code) FROM purchase_receipt_lines prl
                JOIN purchase_order_lines pol ON pol.id = prl.purchase_order_line_id
                JOIN materials m ON m.id = pol.material_id
                WHERE prl.receipt_id = r.id), '[]'::jsonb)
         ) AS data {} WHERE r.id = $1",
        RECEIPT_SELECT,
        receipt_from()
    );
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(exec)
        .await?
        .ok_or_else(|| AppError::NotFound("收货单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

#[derive(Deserialize)]
pub struct ReceiptQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
}

pub async fn list_purchase_receipts(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReceiptQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_purchase,
            user.permissions.view_all_data,
            user.permissions.manage_inventory,
        ],
        "查看收货单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR r.receipt_no ILIKE $1 OR po.order_no ILIKE $1)
            AND ($2::text IS NULL OR r.status = $2)",
        receipt_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR r.receipt_no ILIKE $1 OR po.order_no ILIKE $1)
            AND ($2::text IS NULL OR r.status = $2)
         ORDER BY r.created_at DESC LIMIT $3 OFFSET $4",
        RECEIPT_SELECT,
        receipt_from()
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

pub async fn get_purchase_receipt(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_purchase,
            user.permissions.view_all_data,
            user.permissions.manage_inventory,
        ],
        "查看收货单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_receipt_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct ReceiptLineReq {
    pub purchase_order_line_id: Uuid,
    pub qty: Decimal,
}

#[derive(Deserialize)]
pub struct CreateReceiptReq {
    pub purchase_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
    pub lines: Vec<ReceiptLineReq>,
}

pub async fn create_purchase_receipt(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateReceiptReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一条收货明细".into()));
    }
    for line in &req.lines {
        if line.qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("收货数量必须大于 0".into()));
        }
    }

    let mut tx = state.db.begin().await?;

    // 幂等：同一提交人 + 幂等键，直接返回既有单据
    if let Some(key) = req.idempotency_key.as_deref() {
        if !key.trim().is_empty() {
            let existing = sqlx::query(&format!(
                "SELECT {} AS data {} WHERE r.created_by = $1 AND r.idempotency_key = $2",
                RECEIPT_SELECT,
                receipt_from()
            ))
            .bind(user.account_id)
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(row) = existing {
                tx.commit().await?;
                return Ok(Json(row.get::<Value, _>("data")));
            }
        }
    }

    let po_status: String = sqlx::query_scalar("SELECT status FROM purchase_orders WHERE id = $1")
        .bind(req.purchase_order_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("采购单不存在".into()))?;
    if po_status != "CONFIRMED" {
        return Err(AppError::Conflict("仅已确认的采购单可收货".into()));
    }

    let receipt_no = docno::next_no(&mut tx, "PR").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_receipts
         (receipt_no, purchase_order_id, warehouse_id, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(&receipt_no)
    .bind(req.purchase_order_id)
    .bind(req.warehouse_id)
    .bind(&req.remark)
    .bind(req.idempotency_key.as_deref())
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for line in &req.lines {
        sqlx::query(
            "INSERT INTO purchase_receipt_lines (receipt_id, purchase_order_line_id, qty)
             VALUES ($1,$2,$3)",
        )
        .bind(id)
        .bind(line.purchase_order_line_id)
        .bind(line.qty)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "purchase_receipt",
        Some(&id.to_string()),
        json!({ "receipt_no": receipt_no }),
    )
    .await?;
    let data = load_receipt_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn post_purchase_receipt(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    let mut tx = state.db.begin().await?;

    let head = sqlx::query(
        "SELECT r.status, r.purchase_order_id, r.warehouse_id, po.supplier_id
         FROM purchase_receipts r
         JOIN purchase_orders po ON po.id = r.purchase_order_id
         WHERE r.id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("收货单不存在".into()))?;
    let status: String = head.get("status");
    let warehouse_id: Uuid = head.get("warehouse_id");
    let supplier_id: Uuid = head.get("supplier_id");
    if status != "DRAFT" {
        return Err(AppError::Conflict("仅草稿收货单可过账".into()));
    }

    let lines = sqlx::query(
        "SELECT prl.purchase_order_line_id, pol.material_id, pol.unit_price,
                prl.qty, pol.order_qty, pol.received_qty
         FROM purchase_receipt_lines prl
         JOIN purchase_order_lines pol ON pol.id = prl.purchase_order_line_id
         WHERE prl.receipt_id = $1
         ORDER BY prl.id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;

    let mut total = Decimal::ZERO;
    for line in &lines {
        let line_id: Uuid = line.get("purchase_order_line_id");
        let material_id: Uuid = line.get("material_id");
        let unit_price: Decimal = line.get("unit_price");
        let qty: Decimal = line.get("qty");
        let order_qty: Decimal = line.get("order_qty");
        let received_qty: Decimal = line.get("received_qty");
        if qty > order_qty - received_qty {
            return Err(AppError::BadRequest("收货数量超过采购行剩余数量".into()));
        }
        crate::modules::inventory::apply_material_stock(
            &mut tx,
            material_id,
            warehouse_id,
            qty,
            "PURCHASE_RECEIPT",
            Some(id),
            Some(user.account_id),
            None,
        )
        .await?;
        sqlx::query("UPDATE purchase_order_lines SET received_qty = received_qty + $2 WHERE id = $1")
            .bind(line_id)
            .bind(qty)
            .execute(&mut *tx)
            .await?;
        total += qty * unit_price;
    }

    if total > Decimal::ZERO {
        let doc_no = docno::next_no(&mut tx, "AP").await?;
        sqlx::query(
            "INSERT INTO payables (doc_no, supplier_id, source_type, source_id, amount, status, created_by)
             VALUES ($1,$2,'PURCHASE_RECEIPT',$3,$4,'OPEN',$5)",
        )
        .bind(&doc_no)
        .bind(supplier_id)
        .bind(id)
        .bind(total)
        .bind(user.account_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE purchase_receipts SET status = 'POSTED', posted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "POST",
        "purchase_receipt",
        Some(&id.to_string()),
        json!({ "amount": total.to_string() }),
    )
    .await?;
    let data = load_receipt_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn cancel_purchase_receipt(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query("UPDATE purchase_receipts SET status = 'CANCELLED' WHERE id = $1 AND status = 'DRAFT'")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的收货单可取消".into()));
    }
    audit::record(&mut tx, Some(user.account_id), "CANCEL", "purchase_receipt", Some(&id.to_string()), json!({})).await?;
    let data = load_receipt_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

const REVERSAL_SELECT: &str = "jsonb_build_object(
    'id', rev.id, 'reversal_no', rev.reversal_no,
    'receipt_id', rev.receipt_id, 'receipt_no', r.receipt_no,
    'receipt_line_id', rev.receipt_line_id,
    'material_id', pol.material_id, 'material_code', m.code, 'material_name', m.name,
    'qty', rev.qty::text, 'reason', rev.reason, 'created_at', rev.created_at
)";

fn reversal_from() -> &'static str {
    "FROM purchase_reversals rev
     JOIN purchase_receipts r ON r.id = rev.receipt_id
     JOIN purchase_receipt_lines prl ON prl.id = rev.receipt_line_id
     JOIN purchase_order_lines pol ON pol.id = prl.purchase_order_line_id
     JOIN materials m ON m.id = pol.material_id"
}

#[derive(Deserialize)]
pub struct ReversalQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
}

pub async fn list_purchase_reversals(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReversalQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_purchase,
            user.permissions.view_all_data,
            user.permissions.manage_inventory,
        ],
        "查看采购冲销",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR rev.reversal_no ILIKE $1 OR r.receipt_no ILIKE $1)",
        reversal_from()
    ))
    .bind(&kw)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR rev.reversal_no ILIKE $1 OR r.receipt_no ILIKE $1)
         ORDER BY rev.created_at DESC LIMIT $2 OFFSET $3",
        REVERSAL_SELECT,
        reversal_from()
    ))
    .bind(&kw)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct CreateReversalReq {
    pub receipt_line_id: Uuid,
    pub qty: Decimal,
    pub reason: Option<String>,
}

pub async fn create_purchase_reversal(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateReversalReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_purchase, "采购管理")?;
    if req.qty <= Decimal::ZERO {
        return Err(AppError::BadRequest("冲销数量必须大于 0".into()));
    }

    let mut tx = state.db.begin().await?;
    let line = sqlx::query(
        "SELECT prl.qty, prl.receipt_id, pol.material_id, r.warehouse_id
         FROM purchase_receipt_lines prl
         JOIN purchase_receipts r ON r.id = prl.receipt_id
         JOIN purchase_order_lines pol ON pol.id = prl.purchase_order_line_id
         WHERE prl.id = $1 FOR UPDATE OF prl",
    )
    .bind(req.receipt_line_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("收货明细不存在".into()))?;
    let line_qty: Decimal = line.get("qty");
    let receipt_id: Uuid = line.get("receipt_id");
    let material_id: Uuid = line.get("material_id");
    let warehouse_id: Uuid = line.get("warehouse_id");
    if req.qty > line_qty {
        return Err(AppError::BadRequest("冲销数量不能超过收货数量".into()));
    }

    crate::modules::inventory::apply_material_stock(
        &mut tx,
        material_id,
        warehouse_id,
        -req.qty,
        "PURCHASE_REVERSAL",
        Some(receipt_id),
        Some(user.account_id),
        req.reason.as_deref(),
    )
    .await?;

    sqlx::query("UPDATE purchase_order_lines SET received_qty = received_qty - $2 WHERE id = (SELECT purchase_order_line_id FROM purchase_receipt_lines WHERE id = $1)")
        .bind(req.receipt_line_id)
        .bind(req.qty)
        .execute(&mut *tx)
        .await?;

    let reversal_no = docno::next_no(&mut tx, "PV").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO purchase_reversals (reversal_no, receipt_id, receipt_line_id, qty, reason, created_by)
         VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(&reversal_no)
    .bind(receipt_id)
    .bind(req.receipt_line_id)
    .bind(req.qty)
    .bind(&req.reason)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "purchase_reversal",
        Some(&id.to_string()),
        json!({ "reversal_no": reversal_no, "qty": req.qty.to_string() }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "reversal_no": reversal_no })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/purchase-orders", get(list_purchase_orders).post(create_purchase_order))
        .route("/purchase-orders/:id", get(get_purchase_order))
        .route("/purchase-orders/:id/confirm", post(confirm_purchase_order))
        .route("/purchase-orders/:id/close", post(close_purchase_order))
        .route("/purchase-orders/:id/cancel", post(cancel_purchase_order))
        .route("/purchase-receipts", get(list_purchase_receipts).post(create_purchase_receipt))
        .route("/purchase-receipts/:id", get(get_purchase_receipt))
        .route("/purchase-receipts/:id/post", post(post_purchase_receipt))
        .route("/purchase-receipts/:id/cancel", post(cancel_purchase_receipt))
        .route("/purchase-reversals", get(list_purchase_reversals).post(create_purchase_reversal))
}
