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
use crate::modules::inventory::material_move;
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{gen_no, now_beijing};

// ---------------------------------------------------------------------------
// 采购订单
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PurchaseOrderRow {
    pub id: Uuid,
    pub order_no: String,
    pub supplier_id: Uuid,
    pub supplier_code_snapshot: String,
    pub supplier_name_snapshot: String,
    pub status: String,
    pub remark: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PurchaseOrderLineRow {
    pub id: Uuid,
    pub material_id: Uuid,
    pub material_code_snapshot: String,
    pub material_name_snapshot: String,
    pub unit_snapshot: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub order_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub received_qty: Decimal,
}

#[derive(Debug, Serialize)]
pub struct PurchaseOrderDetail {
    #[serde(flatten)]
    pub order: PurchaseOrderRow,
    pub lines: Vec<PurchaseOrderLineRow>,
}

const PO_COLS: &str = "id, order_no, supplier_id, supplier_code_snapshot, supplier_name_snapshot, status, remark, version, created_at";
const POL_COLS: &str = "id, material_id, material_code_snapshot, material_name_snapshot, unit_snapshot, order_qty, unit_price, received_qty";

#[derive(Debug, Deserialize)]
pub struct PurchaseLineInput {
    pub material_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub order_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreatePurchaseOrderReq {
    pub supplier_id: Uuid,
    pub remark: Option<String>,
    pub lines: Vec<PurchaseLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct VersionReq {
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct ListPurchaseQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub supplier_id: Option<Uuid>,
}

pub fn require_purchase_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.purchase_write {
        Ok(())
    } else {
        Err(forbidden("无权操作采购"))
    }
}

async fn load_po_detail(pool: &sqlx::PgPool, id: Uuid) -> AppResult<PurchaseOrderDetail> {
    let sql = format!("SELECT {PO_COLS} FROM purchase_orders WHERE id=$1");
    let order = sqlx::query_as::<_, PurchaseOrderRow>(&sql)
        .bind(id).fetch_optional(pool).await?
        .ok_or_else(|| not_found("采购订单不存在"))?;
    let lsql = format!("SELECT {POL_COLS} FROM purchase_order_lines WHERE purchase_order_id=$1 ORDER BY material_code_snapshot, id");
    let lines = sqlx::query_as::<_, PurchaseOrderLineRow>(&lsql).bind(id).fetch_all(pool).await?;
    Ok(PurchaseOrderDetail { order, lines })
}

pub async fn list_orders(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListPurchaseQuery>,
) -> AppResult<Json<Page<PurchaseOrderRow>>> {
    require_purchase_write(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM purchase_orders
         WHERE ($1::text IS NULL OR status=$1) AND ($2::uuid IS NULL OR supplier_id=$2)",
    ).bind(q.status.as_deref()).bind(q.supplier_id).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {PO_COLS} FROM purchase_orders
         WHERE ($1::text IS NULL OR status=$1) AND ($2::uuid IS NULL OR supplier_id=$2)
         ORDER BY created_at DESC, id LIMIT $3 OFFSET $4"
    );
    let items = sqlx::query_as::<_, PurchaseOrderRow>(&sql)
        .bind(q.status.as_deref()).bind(q.supplier_id).bind(page_size).bind(offset)
        .fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn get_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    require_purchase_write(&user)?;
    Ok(Json(load_po_detail(&state.db, id).await?))
}

pub async fn create_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreatePurchaseOrderReq>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    require_purchase_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("采购订单明细不能为空"));
    }
    let sup = sqlx::query_as::<_, (String, String, bool)>(
        "SELECT code, name, is_active FROM suppliers WHERE id=$1",
    ).bind(req.supplier_id).fetch_optional(&state.db).await?
     .ok_or_else(|| not_found("供应商不存在"))?;
    if !sup.2 {
        return Err(unprocessable("供应商已停用，不能用于新单"));
    }

    let id = Uuid::new_v4();
    let order_no = gen_no("PC");
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO purchase_orders (id, order_no, supplier_id, supplier_code_snapshot, supplier_name_snapshot, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    ).bind(id).bind(&order_no).bind(req.supplier_id).bind(&sup.0).bind(&sup.1)
     .bind(req.remark.as_deref().unwrap_or("")).bind(user.account_id())
     .execute(&mut *tx).await?;

    for l in &req.lines {
        if l.order_qty <= Decimal::ZERO {
            return Err(unprocessable("订购数量必须为正数"));
        }
        if l.unit_price < Decimal::ZERO {
            return Err(unprocessable("采购单价不能为负"));
        }
        let m = sqlx::query_as::<_, (String, String, String, bool)>(
            "SELECT code, name, unit, is_active FROM materials WHERE id=$1",
        ).bind(l.material_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("物料不存在"))?;
        if !m.3 {
            return Err(unprocessable("物料已停用，不能用于新单"));
        }
        sqlx::query(
            "INSERT INTO purchase_order_lines
             (purchase_order_id, material_id, material_code_snapshot, material_name_snapshot, unit_snapshot, order_qty, unit_price)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        ).bind(id).bind(l.material_id).bind(&m.0).bind(&m.1).bind(&m.2).bind(l.order_qty).bind(l.unit_price)
         .execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_PURCHASE_ORDER",
        "purchase_orders", Some(id.to_string()), None,
        Some(serde_json::json!({"order_no": order_no})), None).await?;
    tx.commit().await?;
    Ok(Json(load_po_detail(&state.db, id).await?))
}

pub async fn confirm_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<VersionReq>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    require_purchase_write(&user)?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE purchase_orders SET status='CONFIRMED', confirmed_at=now(), version=version+1, updated_at=now()
         WHERE id=$1 AND version=$2 AND status='DRAFT'",
    ).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("采购订单状态已变化，无法确认"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CONFIRM_PURCHASE_ORDER",
        "purchase_orders", Some(id.to_string()), None, Some(serde_json::json!({"status":"CONFIRMED"})), None).await?;
    tx.commit().await?;
    Ok(Json(load_po_detail(&state.db, id).await?))
}

pub async fn close_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<VersionReq>,
) -> AppResult<Json<PurchaseOrderDetail>> {
    require_purchase_write(&user)?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE purchase_orders SET status='CLOSED', closed_at=now(), version=version+1, updated_at=now()
         WHERE id=$1 AND version=$2 AND status='CONFIRMED'",
    ).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("采购订单状态已变化，无法关闭"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CLOSE_PURCHASE_ORDER",
        "purchase_orders", Some(id.to_string()), None, Some(serde_json::json!({"status":"CLOSED"})), None).await?;
    tx.commit().await?;
    Ok(Json(load_po_detail(&state.db, id).await?))
}

// ---------------------------------------------------------------------------
// 采购收货
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ReceiptRow {
    pub id: Uuid,
    pub receipt_no: String,
    pub purchase_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub status: String,
    pub remark: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const RECEIPT_COLS: &str = "id, receipt_no, purchase_order_id, warehouse_id, status, remark, version, created_at";

#[derive(Debug, Deserialize)]
pub struct ReceiptLineInput {
    pub purchase_order_line_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreateReceiptReq {
    pub purchase_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
    pub lines: Vec<ReceiptLineInput>,
}

pub async fn create_receipt(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateReceiptReq>,
) -> AppResult<Json<ReceiptRow>> {
    require_purchase_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("收货明细不能为空"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM purchase_receipts WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let sql = format!("SELECT {RECEIPT_COLS} FROM purchase_receipts WHERE id=$1");
            return Ok(Json(sqlx::query_as::<_, ReceiptRow>(&sql).bind(id).fetch_one(&state.db).await?));
        }
    }

    let wh = sqlx::query_as::<_, (String, bool)>("SELECT name, is_active FROM warehouses WHERE id=$1")
        .bind(req.warehouse_id).fetch_optional(&mut *tx).await?
        .ok_or_else(|| not_found("仓库不存在"))?;
    if !wh.1 {
        return Err(unprocessable("仓库已停用，不能收货"));
    }

    let id = Uuid::new_v4();
    let receipt_no = gen_no("PR");
    sqlx::query(
        "INSERT INTO purchase_receipts (id, receipt_no, purchase_order_id, warehouse_id, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    ).bind(id).bind(&receipt_no).bind(req.purchase_order_id).bind(req.warehouse_id)
     .bind(req.remark.as_deref().unwrap_or("")).bind(req.idempotency_key.as_deref()).bind(user.account_id())
     .execute(&mut *tx).await?;

    for l in &req.lines {
        if l.qty <= Decimal::ZERO {
            return Err(unprocessable("收货数量必须为正数"));
        }
        let ol = sqlx::query_as::<_, (Uuid, Decimal, Decimal)>(
            "SELECT material_id, unit_price, order_qty FROM purchase_order_lines WHERE id=$1 AND purchase_order_id=$2",
        ).bind(l.purchase_order_line_id).bind(req.purchase_order_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("采购订单明细不存在"))?;
        sqlx::query(
            "INSERT INTO purchase_receipt_lines (receipt_id, purchase_order_line_id, material_id, qty, unit_price)
             VALUES ($1,$2,$3,$4,$5)",
        ).bind(id).bind(l.purchase_order_line_id).bind(ol.0).bind(l.qty).bind(ol.1)
         .execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_PURCHASE_RECEIPT",
        "purchase_receipts", Some(id.to_string()), None, Some(serde_json::json!({"receipt_no": receipt_no})), None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {RECEIPT_COLS} FROM purchase_receipts WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, ReceiptRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

/// 收货过账：原子更新收货状态、材料库存、库存流水及待财务核对来源。
pub async fn post_receipt(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<ReceiptRow>> {
    require_purchase_write(&user)?;
    let mut tx = state.db.begin().await?;
    let r = sqlx::query_as::<_, (String, Uuid, Uuid, String)>(
        "SELECT receipt_no, purchase_order_id, warehouse_id, status FROM purchase_receipts WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("收货单不存在"))?;
    if r.3 != "DRAFT" {
        return Err(unprocessable("收货单已过账或已冲销"));
    }
    let (receipt_no, po_id, warehouse_id) = (r.0.clone(), r.1, r.2);

    let po_status: String = sqlx::query_scalar("SELECT status FROM purchase_orders WHERE id=$1 FOR UPDATE")
        .bind(po_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("采购订单不存在"))?;
    if po_status != "CONFIRMED" {
        return Err(unprocessable("仅已确认且未关闭的采购订单可收货"));
    }

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Decimal, Decimal)>(
        "SELECT id, purchase_order_line_id, material_id, qty, unit_price
         FROM purchase_receipt_lines WHERE receipt_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;
    if lines.is_empty() {
        return Err(unprocessable("收货单无明细"));
    }

    let biz_date: NaiveDate = now_beijing().date_naive();
    let sup_id: Uuid = sqlx::query_scalar("SELECT supplier_id FROM purchase_orders WHERE id=$1")
        .bind(po_id).fetch_one(&mut *tx).await?;
    let partner_name: String = sqlx::query_scalar("SELECT supplier_name_snapshot FROM purchase_orders WHERE id=$1")
        .bind(po_id).fetch_one(&mut *tx).await?;

    for (line_id, po_line_id, material_id, qty, unit_price) in &lines {
        // 冻结订单余量，防超收（行锁）
        let (order_qty, received): (Decimal, Decimal) = sqlx::query_as(
            "SELECT order_qty, received_qty FROM purchase_order_lines WHERE id=$1 FOR UPDATE",
        ).bind(po_line_id).fetch_one(&mut *tx).await?;
        if received + qty > order_qty {
            return Err(unprocessable("累计净收货数量不能超过订单数量"));
        }
        sqlx::query(
            "UPDATE purchase_order_lines SET received_qty=received_qty+$1, version=version+1 WHERE id=$2",
        ).bind(qty).bind(po_line_id).execute(&mut *tx).await?;

        material_move(&mut tx, warehouse_id, *material_id, "IN", *qty,
            "PURCHASE_RECEIPT", Some(id), &receipt_no, "", user.account_id()).await?;

        // 待核对应付候选（确认前不计入正式余额）
        let amount = (*qty) * (*unit_price);
        insert_candidate(&mut tx, "PURCHASE_PAYABLE", "PURCHASE_RECEIPT", Some(id), &receipt_no,
            Some(*line_id), "SUPPLIER", Some(sup_id), &partner_name, biz_date, *qty, *unit_price, amount).await?;
    }

    sqlx::query("UPDATE purchase_receipts SET status='POSTED', posted_at=now(), version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_PURCHASE_RECEIPT",
        "purchase_receipts", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {RECEIPT_COLS} FROM purchase_receipts WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, ReceiptRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

#[derive(Debug, Deserialize)]
pub struct ReversalLineInput {
    pub receipt_line_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreateReversalReq {
    pub receipt_id: Uuid,
    pub reason: String,
    pub idempotency_key: Option<String>,
    pub lines: Vec<ReversalLineInput>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ReversalRow {
    pub id: Uuid,
    pub reversal_no: String,
    pub receipt_id: Uuid,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

/// 采购收货冲销：关联原收货，不能超过未冲销数量，并按当前可用库存校验扣减。
pub async fn create_reversal(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateReversalReq>,
) -> AppResult<Json<ReversalRow>> {
    require_purchase_write(&user)?;
    if req.reason.trim().is_empty() {
        return Err(unprocessable("冲销必须填写原因"));
    }
    if req.lines.is_empty() {
        return Err(unprocessable("冲销明细不能为空"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM purchase_receipt_reversals WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let row = sqlx::query_as::<_, ReversalRow>(
                "SELECT id, reversal_no, receipt_id, reason, created_at FROM purchase_receipt_reversals WHERE id=$1",
            ).bind(id).fetch_one(&state.db).await?;
            return Ok(Json(row));
        }
    }

    let r = sqlx::query_as::<_, (String, Uuid, Uuid, String)>(
        "SELECT receipt_no, purchase_order_id, warehouse_id, status FROM purchase_receipts WHERE id=$1 FOR UPDATE",
    ).bind(req.receipt_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("收货单不存在"))?;
    if r.3 != "POSTED" {
        return Err(unprocessable("仅已过账的收货单可冲销"));
    }
    let (receipt_no, po_id, warehouse_id) = (r.0.clone(), r.1, r.2);

    let biz_date: NaiveDate = now_beijing().date_naive();
    let sup_id: Uuid = sqlx::query_scalar("SELECT supplier_id FROM purchase_orders WHERE id=$1")
        .bind(po_id).fetch_one(&mut *tx).await?;
    let partner_name: String = sqlx::query_scalar("SELECT supplier_name_snapshot FROM purchase_orders WHERE id=$1")
        .bind(po_id).fetch_one(&mut *tx).await?;

    let rev_id = Uuid::new_v4();
    let rev_no = gen_no("PRR");
    sqlx::query(
        "INSERT INTO purchase_receipt_reversals (id, reversal_no, receipt_id, idempotency_key, reason, created_by)
         VALUES ($1,$2,$3,$4,$5,$6)",
    ).bind(rev_id).bind(&rev_no).bind(req.receipt_id).bind(req.idempotency_key.as_deref())
     .bind(req.reason.trim()).bind(user.account_id()).execute(&mut *tx).await?;

    for l in &req.lines {
        if l.qty <= Decimal::ZERO {
            return Err(unprocessable("冲销数量必须为正数"));
        }
        let (material_id, qty, unit_price, reversed): (Uuid, Decimal, Decimal, Decimal) = sqlx::query_as(
            "SELECT material_id, qty, unit_price, reversed_qty FROM purchase_receipt_lines WHERE id=$1 AND receipt_id=$2 FOR UPDATE",
        ).bind(l.receipt_line_id).bind(req.receipt_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("收货明细不存在"))?;
        if reversed + l.qty > qty {
            return Err(unprocessable("冲销数量不能超过原收货未冲销数量"));
        }
        sqlx::query("UPDATE purchase_receipt_lines SET reversed_qty=reversed_qty+$1 WHERE id=$2")
            .bind(l.qty).bind(l.receipt_line_id).execute(&mut *tx).await?;

        // 按当前可用库存校验（material_move 内会拒绝负库存）
        material_move(&mut tx, warehouse_id, material_id, "OUT", l.qty,
            "PURCHASE_RECEIPT_REVERSAL", Some(rev_id), &rev_no, "采购冲销", user.account_id()).await?;

        let rev_line_id = Uuid::new_v4();
        sqlx::query("INSERT INTO purchase_receipt_reversal_lines (id, reversal_id, receipt_line_id, qty) VALUES ($1,$2,$3,$4)")
            .bind(rev_line_id).bind(rev_id).bind(l.receipt_line_id).bind(l.qty)
            .execute(&mut *tx).await?;

        // 负向应付调整候选
        let amount = -(l.qty * unit_price);
        insert_candidate(&mut tx, "PURCHASE_PAYABLE", "PURCHASE_RECEIPT_REVERSAL", Some(rev_id), &rev_no,
            Some(rev_line_id), "SUPPLIER", Some(sup_id), &partner_name, biz_date, -l.qty, unit_price, amount).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "REVERSE_PURCHASE_RECEIPT",
        "purchase_receipts", Some(req.receipt_id.to_string()), None,
        Some(serde_json::json!({"reversal_no": rev_no, "reason": req.reason, "receipt_no": receipt_no})), None).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, ReversalRow>(
        "SELECT id, reversal_no, receipt_id, reason, created_at FROM purchase_receipt_reversals WHERE id=$1",
    ).bind(rev_id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 财务候选写入（与来源业务同事务）
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub async fn insert_candidate(
    tx: &mut sqlx::PgConnection,
    kind: &str,
    source_type: &str,
    source_id: Option<Uuid>,
    source_no: &str,
    source_line_id: Option<Uuid>,
    partner_type: &str,
    partner_id: Option<Uuid>,
    partner_name: &str,
    source_date: NaiveDate,
    qty: Decimal,
    unit_price: Decimal,
    amount: Decimal,
) -> AppResult<()> {
    let candidate_no = gen_no("FC");
    let inserted = sqlx::query(
        "INSERT INTO finance_candidates
         (candidate_no, kind, source_type, source_id, source_no, source_line_id, partner_type, partner_id,
          partner_name_snapshot, source_date, qty, unit_price, amount)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)
         ON CONFLICT (source_type, source_line_id, kind) DO NOTHING",
    ).bind(&candidate_no).bind(kind).bind(source_type).bind(source_id).bind(source_no).bind(source_line_id)
     .bind(partner_type).bind(partner_id).bind(partner_name).bind(source_date).bind(qty).bind(unit_price).bind(amount)
     .execute(&mut *tx).await?.rows_affected();
    if inserted == 0 {
        return Err(conflict("该来源行已生成过财务候选"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/purchase-orders", get(list_orders).post(create_order))
        .route("/purchase-orders/:id", get(get_order))
        .route("/purchase-orders/:id/confirm", post(confirm_order))
        .route("/purchase-orders/:id/close", post(close_order))
        .route("/purchase-receipts", post(create_receipt))
        .route("/purchase-receipts/:id/post", post(post_receipt))
        .route("/purchase-receipts/reversals", post(create_reversal))
}
