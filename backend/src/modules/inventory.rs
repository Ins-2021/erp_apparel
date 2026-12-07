use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{conflict, forbidden, not_found, unprocessable, AppResult};
use crate::paging::Page;
use crate::state::AppState;
use crate::util::gen_no;
use crate::audit;

// ---------------------------------------------------------------------------
// 库存过账服务（供采购/生产/成品/外协/调拨/盘点等复用）
// ---------------------------------------------------------------------------

/// 材料库存变动。库存不足时拒绝，绝不产生负库存。
#[allow(clippy::too_many_arguments)]
pub async fn material_move(
    tx: &mut sqlx::PgConnection,
    warehouse_id: Uuid,
    material_id: Uuid,
    direction: &str, // "IN" | "OUT"
    qty: Decimal,
    source_type: &str,
    source_id: Option<Uuid>,
    source_no: &str,
    remark: &str,
    actor: Uuid,
) -> AppResult<Decimal> {
    if qty <= Decimal::ZERO {
        return Err(unprocessable("数量必须为正数"));
    }
    // 锁定结存行，避免并发丢失更新
    sqlx::query(
        "INSERT INTO material_stocks (warehouse_id, material_id, qty) VALUES ($1,$2,0)
         ON CONFLICT (warehouse_id, material_id) DO NOTHING",
    )
    .bind(warehouse_id).bind(material_id).execute(&mut *tx).await?;

    let current: Decimal = sqlx::query_scalar(
        "SELECT qty FROM material_stocks WHERE warehouse_id=$1 AND material_id=$2 FOR UPDATE",
    )
    .bind(warehouse_id).bind(material_id).fetch_one(&mut *tx).await?;

    let after = if direction == "IN" { current + qty } else { current - qty };
    if after < Decimal::ZERO {
        return Err(unprocessable("库存不足，不能扣减"));
    }
    sqlx::query(
        "UPDATE material_stocks SET qty=$1, version=version+1, updated_at=now()
         WHERE warehouse_id=$2 AND material_id=$3",
    ).bind(after).bind(warehouse_id).bind(material_id).execute(&mut *tx).await?;

    let ledger_qty = if direction == "IN" { qty } else { -qty };
    sqlx::query(
        "INSERT INTO inventory_ledger
         (warehouse_id, material_id, direction, qty, balance_after, source_type, source_id, source_no, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
    ).bind(warehouse_id).bind(material_id).bind(direction).bind(ledger_qty).bind(after)
     .bind(source_type).bind(source_id).bind(source_no).bind(remark).bind(actor)
     .execute(&mut *tx).await?;

    Ok(after)
}

/// 成品库存变动（款号 × 颜色 × 尺码）。
#[allow(clippy::too_many_arguments)]
pub async fn finished_move(
    tx: &mut sqlx::PgConnection,
    warehouse_id: Uuid,
    style_id: Uuid,
    color_id: Uuid,
    size_id: Uuid,
    direction: &str,
    qty: i32,
    source_type: &str,
    source_id: Option<Uuid>,
    source_no: &str,
    remark: &str,
    actor: Uuid,
) -> AppResult<i32> {
    if qty <= 0 {
        return Err(unprocessable("数量必须为正整数"));
    }
    sqlx::query(
        "INSERT INTO finished_stocks (warehouse_id, style_id, color_id, size_id, qty) VALUES ($1,$2,$3,$4,0)
         ON CONFLICT (warehouse_id, style_id, color_id, size_id) DO NOTHING",
    ).bind(warehouse_id).bind(style_id).bind(color_id).bind(size_id).execute(&mut *tx).await?;

    let current: i32 = sqlx::query_scalar(
        "SELECT qty FROM finished_stocks WHERE warehouse_id=$1 AND style_id=$2 AND color_id=$3 AND size_id=$4 FOR UPDATE",
    ).bind(warehouse_id).bind(style_id).bind(color_id).bind(size_id).fetch_one(&mut *tx).await?;

    let after = if direction == "IN" { current + qty } else { current - qty };
    if after < 0 {
        return Err(unprocessable("成品库存不足，不能扣减"));
    }
    sqlx::query(
        "UPDATE finished_stocks SET qty=$1, version=version+1, updated_at=now()
         WHERE warehouse_id=$2 AND style_id=$3 AND color_id=$4 AND size_id=$5",
    ).bind(after).bind(warehouse_id).bind(style_id).bind(color_id).bind(size_id)
     .execute(&mut *tx).await?;

    let ledger_qty = if direction == "IN" { qty } else { -qty };
    sqlx::query(
        "INSERT INTO finished_ledger
         (warehouse_id, style_id, color_id, size_id, direction, qty, balance_after, source_type, source_id, source_no, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
    ).bind(warehouse_id).bind(style_id).bind(color_id).bind(size_id).bind(direction)
     .bind(ledger_qty).bind(after).bind(source_type).bind(source_id).bind(source_no).bind(remark).bind(actor)
     .execute(&mut *tx).await?;

    Ok(after)
}

// ---------------------------------------------------------------------------
// 查询
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct MaterialStockRow {
    pub warehouse_id: Uuid,
    pub warehouse_name: String,
    pub material_id: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub unit: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct LedgerRow {
    pub id: i64,
    pub warehouse_id: Uuid,
    pub material_id: Uuid,
    pub direction: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub balance_after: Decimal,
    pub source_type: String,
    pub source_no: String,
    pub remark: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct FinishedStockRow {
    pub warehouse_id: Uuid,
    pub warehouse_name: String,
    pub style_id: Uuid,
    pub style_no: String,
    pub color_id: Uuid,
    pub color_name: String,
    pub size_id: Uuid,
    pub size_name: String,
    pub qty: i32,
}

#[derive(Debug, Deserialize)]
pub struct StockQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub warehouse_id: Option<Uuid>,
    pub material_id: Option<Uuid>,
    pub style_id: Option<Uuid>,
}

pub async fn list_material_stocks(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Query(q): Query<StockQuery>,
) -> AppResult<Json<Page<MaterialStockRow>>> {
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM material_stocks
         WHERE ($1::uuid IS NULL OR warehouse_id=$1) AND ($2::uuid IS NULL OR material_id=$2)",
    ).bind(q.warehouse_id).bind(q.material_id).fetch_one(&state.db).await?;

    let items = sqlx::query_as::<_, MaterialStockRow>(
        "SELECT ms.warehouse_id, w.name AS warehouse_name, ms.material_id, m.code AS material_code,
                m.name AS material_name, m.unit, ms.qty
         FROM material_stocks ms
         JOIN warehouses w ON w.id = ms.warehouse_id
         JOIN materials m ON m.id = ms.material_id
         WHERE ($1::uuid IS NULL OR ms.warehouse_id=$1) AND ($2::uuid IS NULL OR ms.material_id=$2)
         ORDER BY w.name, m.code LIMIT $3 OFFSET $4",
    ).bind(q.warehouse_id).bind(q.material_id).bind(page_size).bind(offset)
     .fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn list_ledger(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Query(q): Query<StockQuery>,
) -> AppResult<Json<Page<LedgerRow>>> {
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM inventory_ledger
         WHERE ($1::uuid IS NULL OR warehouse_id=$1) AND ($2::uuid IS NULL OR material_id=$2)",
    ).bind(q.warehouse_id).bind(q.material_id).fetch_one(&state.db).await?;
    let items = sqlx::query_as::<_, LedgerRow>(
        "SELECT id, warehouse_id, material_id, direction, qty, balance_after, source_type, source_no, remark, created_at
         FROM inventory_ledger
         WHERE ($1::uuid IS NULL OR warehouse_id=$1) AND ($2::uuid IS NULL OR material_id=$2)
         ORDER BY id DESC LIMIT $3 OFFSET $4",
    ).bind(q.warehouse_id).bind(q.material_id).bind(page_size).bind(offset)
     .fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn list_finished_stocks(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
    Query(q): Query<StockQuery>,
) -> AppResult<Json<Page<FinishedStockRow>>> {
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finished_stocks
         WHERE ($1::uuid IS NULL OR warehouse_id=$1) AND ($2::uuid IS NULL OR style_id=$2)",
    ).bind(q.warehouse_id).bind(q.style_id).fetch_one(&state.db).await?;
    let items = sqlx::query_as::<_, FinishedStockRow>(
        "SELECT fs.warehouse_id, w.name AS warehouse_name, fs.style_id, s.code AS style_no,
                fs.color_id, c.name AS color_name, fs.size_id, sz.name AS size_name, fs.qty
         FROM finished_stocks fs
         JOIN warehouses w ON w.id = fs.warehouse_id
         JOIN styles s ON s.id = fs.style_id
         JOIN colors c ON c.id = fs.color_id
         JOIN sizes sz ON sz.id = fs.size_id
         WHERE ($1::uuid IS NULL OR fs.warehouse_id=$1) AND ($2::uuid IS NULL OR fs.style_id=$2)
         ORDER BY w.name, s.code, c.name, sz.sort_order LIMIT $3 OFFSET $4",
    ).bind(q.warehouse_id).bind(q.style_id).bind(page_size).bind(offset)
     .fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

// ---------------------------------------------------------------------------
// 仓间调拨（一端扣减、一端增加，两仓分别产生流水）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct TransferLineInput {
    pub material_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreateTransferReq {
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    pub remark: Option<String>,
    pub lines: Vec<TransferLineInput>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TransferRow {
    pub id: Uuid,
    pub transfer_no: String,
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    pub status: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

fn require_inventory_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.inventory_write {
        Ok(())
    } else {
        Err(forbidden("无权操作库存"))
    }
}

pub async fn create_transfer(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateTransferReq>,
) -> AppResult<Json<TransferRow>> {
    require_inventory_write(&user)?;
    if req.from_warehouse_id == req.to_warehouse_id {
        return Err(unprocessable("调出与调入仓库不能相同"));
    }
    if req.lines.is_empty() {
        return Err(unprocessable("调拨明细不能为空"));
    }
    let mut tx = state.db.begin().await?;
    let id = Uuid::new_v4();
    let no = gen_no("TRF");
    sqlx::query(
        "INSERT INTO stock_transfers (id, transfer_no, from_warehouse_id, to_warehouse_id, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    ).bind(id).bind(&no).bind(req.from_warehouse_id).bind(req.to_warehouse_id)
     .bind(req.remark.as_deref().unwrap_or("")).bind(req.idempotency_key.as_deref()).bind(user.account_id())
     .execute(&mut *tx).await?;
    for l in &req.lines {
        sqlx::query("INSERT INTO stock_transfer_lines (transfer_id, material_id, qty) VALUES ($1,$2,$3)")
            .bind(id).bind(l.material_id).bind(l.qty).execute(&mut *tx).await?;
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_STOCK_TRANSFER",
        "stock_transfers", Some(id.to_string()), None, Some(serde_json::json!({"transfer_no": no})), None).await?;
    tx.commit().await?;
    let row = sqlx::query_as::<_, TransferRow>(
        "SELECT id, transfer_no, from_warehouse_id, to_warehouse_id, status, version, created_at FROM stock_transfers WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub async fn post_transfer(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<TransferRow>> {
    require_inventory_write(&user)?;
    let mut tx = state.db.begin().await?;
    let tr = sqlx::query_as::<_, (String, Uuid, Uuid, String)>(
        "SELECT transfer_no, from_warehouse_id, to_warehouse_id, status FROM stock_transfers WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("调拨单不存在"))?;
    if tr.3 != "DRAFT" {
        return Err(unprocessable("调拨单已过账"));
    }
    let lines = sqlx::query_as::<_, (Uuid, Decimal)>(
        "SELECT material_id, qty FROM stock_transfer_lines WHERE transfer_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;

    for (material_id, qty) in &lines {
        material_move(&mut tx, tr.1, *material_id, "OUT", *qty, "STOCK_TRANSFER", Some(id), &tr.0, "", user.account_id()).await?;
        material_move(&mut tx, tr.2, *material_id, "IN", *qty, "STOCK_TRANSFER", Some(id), &tr.0, "", user.account_id()).await?;
    }
    sqlx::query("UPDATE stock_transfers SET status='POSTED', posted_at=now(), version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_STOCK_TRANSFER",
        "stock_transfers", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, TransferRow>(
        "SELECT id, transfer_no, from_warehouse_id, to_warehouse_id, status, version, created_at FROM stock_transfers WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 盘点（按账面与实盘差异产生盘盈/盘亏流水）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct StocktakeLineInput {
    pub material_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub actual_qty: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreateStocktakeReq {
    pub warehouse_id: Uuid,
    pub lines: Vec<StocktakeLineInput>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct StocktakeRow {
    pub id: Uuid,
    pub stocktake_no: String,
    pub warehouse_id: Uuid,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

pub async fn create_stocktake(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateStocktakeReq>,
) -> AppResult<Json<StocktakeRow>> {
    require_inventory_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("盘点明细不能为空"));
    }
    let mut tx = state.db.begin().await?;
    let id = Uuid::new_v4();
    let no = gen_no("STK");
    sqlx::query("INSERT INTO stocktakes (id, stocktake_no, warehouse_id, created_by) VALUES ($1,$2,$3,$4)")
        .bind(id).bind(&no).bind(req.warehouse_id).bind(user.account_id()).execute(&mut *tx).await?;
    for l in &req.lines {
        let book: Decimal = sqlx::query_scalar(
            "SELECT COALESCE((SELECT qty FROM material_stocks WHERE warehouse_id=$1 AND material_id=$2),0)",
        ).bind(req.warehouse_id).bind(l.material_id).fetch_one(&mut *tx).await?;
        sqlx::query(
            "INSERT INTO stocktake_lines (stocktake_id, material_id, book_qty, actual_qty, diff_qty)
             VALUES ($1,$2,$3,$4,$5)",
        ).bind(id).bind(l.material_id).bind(book).bind(l.actual_qty).bind(l.actual_qty - book)
         .execute(&mut *tx).await?;
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_STOCKTAKE",
        "stocktakes", Some(id.to_string()), None, Some(serde_json::json!({"stocktake_no": no})), None).await?;
    tx.commit().await?;
    let row = sqlx::query_as::<_, StocktakeRow>(
        "SELECT id, stocktake_no, warehouse_id, status, created_at FROM stocktakes WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub async fn post_stocktake(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<StocktakeRow>> {
    require_inventory_write(&user)?;
    let mut tx = state.db.begin().await?;
    let st = sqlx::query_as::<_, (String, Uuid, String)>(
        "SELECT stocktake_no, warehouse_id, status FROM stocktakes WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("盘点单不存在"))?;
    if st.2 != "DRAFT" {
        return Err(unprocessable("盘点单已过账"));
    }
    let lines = sqlx::query_as::<_, (Uuid, Decimal, Decimal, Decimal)>(
        "SELECT material_id, book_qty, actual_qty, diff_qty FROM stocktake_lines WHERE stocktake_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;

    for (material_id, book, actual, diff) in &lines {
        // 账面已变化时拒绝过账，要求重新盘点
        let current: Decimal = sqlx::query_scalar(
            "SELECT COALESCE((SELECT qty FROM material_stocks WHERE warehouse_id=$1 AND material_id=$2),0) FOR UPDATE",
        ).bind(st.1).bind(material_id).fetch_one(&mut *tx).await?;
        if current != *book {
            return Err(conflict("盘点期间结存已变化，请重新盘点"));
        }
        if *diff > Decimal::ZERO {
            material_move(&mut tx, st.1, *material_id, "IN", *diff, "STOCKTAKE", Some(id), &st.0, "盘盈", user.account_id()).await?;
        } else if *diff < Decimal::ZERO {
            material_move(&mut tx, st.1, *material_id, "OUT", -*diff, "STOCKTAKE", Some(id), &st.0, "盘亏", user.account_id()).await?;
        }
        let _ = actual;
    }
    sqlx::query("UPDATE stocktakes SET status='POSTED', posted_at=now(), updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_STOCKTAKE",
        "stocktakes", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, StocktakeRow>(
        "SELECT id, stocktake_no, warehouse_id, status, created_at FROM stocktakes WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/inventory/material-stocks", get(list_material_stocks))
        .route("/inventory/material-ledger", get(list_ledger))
        .route("/inventory/finished-stocks", get(list_finished_stocks))
        .route("/inventory/transfers", post(create_transfer))
        .route("/inventory/transfers/:id/post", post(post_transfer))
        .route("/inventory/stocktakes", post(create_stocktake))
        .route("/inventory/stocktakes/:id/post", post(post_stocktake))
}
