use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audit;
use crate::auth::AuthUser;
use crate::error::{forbidden, not_found, unprocessable, AppResult};
use crate::modules::inventory::finished_move;
use crate::modules::purchase::insert_candidate;
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{gen_no, now_beijing};

// ---------------------------------------------------------------------------
// 销售退货单（关联原销售发货单及其明细）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SalesReturnRow {
    pub id: Uuid,
    pub return_no: String,
    pub shipment_id: Uuid,
    pub customer_id: Uuid,
    pub warehouse_id: Option<Uuid>,
    pub status: String,
    pub reason: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const RETURN_COLS: &str = "id, return_no, shipment_id, customer_id, warehouse_id, status, reason, version, created_at";

#[derive(Debug, Deserialize)]
pub struct ReturnLineInput {
    pub shipment_line_id: Uuid,
    pub returned_style_id: Uuid,
    pub returned_color_id: Uuid,
    pub returned_size_id: Uuid,
    pub qty: i32,
}

#[derive(Debug, Deserialize)]
pub struct CreateReturnReq {
    pub shipment_id: Uuid,
    pub warehouse_id: Option<Uuid>,
    pub reason: Option<String>,
    pub idempotency_key: Option<String>,
    pub lines: Vec<ReturnLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct ListReturnQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
}

pub fn require_returns_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.returns_write {
        Ok(())
    } else {
        Err(forbidden("无权操作退货/换货"))
    }
}

pub async fn list_returns(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListReturnQuery>,
) -> AppResult<Json<Page<SalesReturnRow>>> {
    require_returns_write(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sales_returns WHERE ($1::text IS NULL OR status=$1)",
    ).bind(q.status.as_deref()).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {RETURN_COLS} FROM sales_returns WHERE ($1::text IS NULL OR status=$1)
         ORDER BY created_at DESC, id LIMIT $2 OFFSET $3"
    );
    let items = sqlx::query_as::<_, SalesReturnRow>(&sql)
        .bind(q.status.as_deref()).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn create_return(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateReturnReq>,
) -> AppResult<Json<SalesReturnRow>> {
    require_returns_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("退货明细不能为空"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM sales_returns WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let sql = format!("SELECT {RETURN_COLS} FROM sales_returns WHERE id=$1");
            return Ok(Json(sqlx::query_as::<_, SalesReturnRow>(&sql).bind(id).fetch_one(&state.db).await?));
        }
    }

    let sh = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT customer_id, status FROM shipments WHERE id=$1",
    ).bind(req.shipment_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("原发货单不存在"))?;
    if sh.1 != "POSTED" {
        return Err(unprocessable("仅已过账的发货单可退货"));
    }
    let customer_id = sh.0;

    let id = Uuid::new_v4();
    let return_no = gen_no("RT");
    sqlx::query(
        "INSERT INTO sales_returns (id, return_no, shipment_id, customer_id, warehouse_id, reason, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    ).bind(id).bind(&return_no).bind(req.shipment_id).bind(customer_id).bind(req.warehouse_id)
     .bind(req.reason.as_deref().unwrap_or("")).bind(req.idempotency_key.as_deref()).bind(user.account_id())
     .execute(&mut *tx).await?;

    for l in &req.lines {
        if l.qty <= 0 {
            return Err(unprocessable("退货数量必须为正整数"));
        }
        let sl = sqlx::query_as::<_, (i32, String, String, String)>(
            "SELECT actual_qty, original_style_no_snapshot, original_color_name_snapshot, original_size_name_snapshot
             FROM shipment_lines WHERE id=$1 AND shipment_id=$2",
        ).bind(l.shipment_line_id).bind(req.shipment_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("发货明细不存在"))?;

        // 累计退货数量不得超过实际已发数量（减去此前已登记退货）
        let already: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(rl.qty),0) FROM sales_return_lines rl
             JOIN sales_returns r ON r.id = rl.return_id
             WHERE rl.shipment_line_id=$1",
        ).bind(l.shipment_line_id).fetch_one(&mut *tx).await?;
        if already as i32 + l.qty > sl.0 {
            return Err(unprocessable("累计退货数量不得超过该发货明细的实际已发数量"));
        }
        // 退回规格快照（默认与原发货规格一致）
        let rs = sqlx::query_as::<_, (String, String, String)>(
            "SELECT s.code, c.name, sz.name FROM styles s, colors c, sizes sz WHERE s.id=$1 AND c.id=$2 AND sz.id=$3",
        ).bind(l.returned_style_id).bind(l.returned_color_id).bind(l.returned_size_id)
         .fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("退回规格不存在"))?;

        sqlx::query(
            "INSERT INTO sales_return_lines
             (return_id, shipment_line_id, original_style_no_snapshot, original_color_name_snapshot, original_size_name_snapshot,
              returned_style_id, returned_color_id, returned_size_id, qty)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        ).bind(id).bind(l.shipment_line_id).bind(&sl.1).bind(&sl.2).bind(&sl.3)
         .bind(l.returned_style_id).bind(l.returned_color_id).bind(l.returned_size_id).bind(l.qty)
         .execute(&mut *tx).await?;
        let _ = rs;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_SALES_RETURN",
        "sales_returns", Some(id.to_string()), None, Some(serde_json::json!({"return_no": return_no})), None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {RETURN_COLS} FROM sales_returns WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, SalesReturnRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

/// 退货收货：指定启用仓库，退回成品进入“待验收”状态（不参与可用量或配货）。
pub async fn receive_return(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<WarehouseReq>,
) -> AppResult<Json<SalesReturnRow>> {
    require_returns_write(&user)?;
    let mut tx = state.db.begin().await?;
    let r = sqlx::query_as::<_, (String, String, Option<Uuid>)>(
        "SELECT return_no, status, warehouse_id FROM sales_returns WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("退货单不存在"))?;
    if r.1 != "DRAFT" {
        return Err(unprocessable("退货单已收货或已验收"));
    }
    let warehouse_id = req.warehouse_id.or(r.2).ok_or_else(|| unprocessable("必须指定收货仓库"))?;
    let wh_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM warehouses WHERE id=$1 AND is_active)")
        .bind(warehouse_id).fetch_one(&mut *tx).await?;
    if !wh_ok {
        return Err(unprocessable("仓库不存在或已停用"));
    }

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, i32)>(
        "SELECT id, returned_style_id, returned_color_id, returned_size_id, qty FROM sales_return_lines WHERE return_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;
    for (line_id, style_id, color_id, size_id, qty) in &lines {
        sqlx::query(
            "INSERT INTO return_pending_stock (return_id, return_line_id, style_id, color_id, size_id, qty)
             VALUES ($1,$2,$3,$4,$5,$6)",
        ).bind(id).bind(line_id).bind(style_id).bind(color_id).bind(size_id).bind(qty)
         .execute(&mut *tx).await?;
    }

    sqlx::query("UPDATE sales_returns SET status='RECEIVED', warehouse_id=$1, version=version+1, updated_at=now() WHERE id=$2")
        .bind(warehouse_id).bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "RECEIVE_SALES_RETURN",
        "sales_returns", Some(id.to_string()), None, Some(serde_json::json!({"warehouse_id": warehouse_id})), None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {RETURN_COLS} FROM sales_returns WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, SalesReturnRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

#[derive(Debug, Deserialize)]
pub struct WarehouseReq {
    pub warehouse_id: Option<Uuid>,
}

// ---------------------------------------------------------------------------
// 退货验收：按可用 / 次品 / 报废分流
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct AcceptanceLineInput {
    pub return_line_id: Uuid,
    pub qty_available: i32,
    pub qty_defect: i32,
    pub qty_scrap: i32,
}

#[derive(Debug, Deserialize)]
pub struct AcceptReturnReq {
    pub idempotency_key: Option<String>,
    pub lines: Vec<AcceptanceLineInput>,
}

#[derive(Debug, Serialize)]
pub struct AcceptanceResult {
    pub return_id: Uuid,
    pub status: String,
}

pub async fn accept_return(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<AcceptReturnReq>,
) -> AppResult<Json<AcceptanceResult>> {
    require_returns_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("验收明细不能为空"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM return_acceptances WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(_acc) = existing {
            tx.rollback().await?;
            return Ok(Json(AcceptanceResult { return_id: id, status: "ACCEPTED".into() }));
        }
    }

    let r = sqlx::query_as::<_, (String, String, Option<Uuid>)>(
        "SELECT return_no, status, warehouse_id FROM sales_returns WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("退货单不存在"))?;
    if r.1 != "RECEIVED" {
        return Err(unprocessable("仅已收货的退货单可验收"));
    }
    let warehouse_id = r.2.ok_or_else(|| unprocessable("退货单未指定仓库"))?;

    let acc_id = Uuid::new_v4();
    sqlx::query("INSERT INTO return_acceptances (id, return_id, warehouse_id, idempotency_key, created_by) VALUES ($1,$2,$3,$4,$5)")
        .bind(acc_id).bind(id).bind(warehouse_id).bind(req.idempotency_key.as_deref()).bind(user.account_id())
        .execute(&mut *tx).await?;

    let biz_date = now_beijing().date_naive();
    let customer_id: Uuid = sqlx::query_scalar("SELECT customer_id FROM sales_returns WHERE id=$1")
        .bind(id).fetch_one(&mut *tx).await?;
    let partner_name: String = sqlx::query_scalar(
        "SELECT so.customer_name_snapshot FROM sales_returns sr
         JOIN shipments sh ON sh.id = sr.shipment_id
         JOIN sales_orders so ON so.id = sh.sales_order_id
         WHERE sr.id=$1",
    ).bind(id).fetch_optional(&mut *tx).await?.unwrap_or_default();

    for l in &req.lines {
        if l.qty_available < 0 || l.qty_defect < 0 || l.qty_scrap < 0 {
            return Err(unprocessable("分流数量不能为负"));
        }
        let (returned_qty, accepted, style_id, color_id, size_id, shipment_line_id): (i32, i32, Uuid, Uuid, Uuid, Uuid) =
            sqlx::query_as(
                "SELECT qty, accepted_qty, returned_style_id, returned_color_id, returned_size_id, shipment_line_id
                 FROM sales_return_lines WHERE id=$1 AND return_id=$2 FOR UPDATE",
            ).bind(l.return_line_id).bind(id).fetch_optional(&mut *tx).await?
             .ok_or_else(|| not_found("退货明细不存在"))?;
        let split = l.qty_available + l.qty_defect + l.qty_scrap;
        if split <= 0 {
            return Err(unprocessable("验收分流数量必须大于零"));
        }
        if accepted + split > returned_qty {
            return Err(unprocessable("验收数量不得超过退货数量"));
        }
        let original_price: Decimal = sqlx::query_scalar("SELECT unit_price FROM shipment_lines WHERE id=$1")
            .bind(shipment_line_id).fetch_one(&mut *tx).await?;

        sqlx::query("UPDATE sales_return_lines SET accepted_qty=accepted_qty+$1 WHERE id=$2")
            .bind(split).bind(l.return_line_id).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO return_acceptance_lines (acceptance_id, return_line_id, qty_available, qty_defect, qty_scrap) VALUES ($1,$2,$3,$4,$5)")
            .bind(acc_id).bind(l.return_line_id).bind(l.qty_available).bind(l.qty_defect).bind(l.qty_scrap)
            .execute(&mut *tx).await?;
        sqlx::query("UPDATE return_pending_stock SET accepted_qty=accepted_qty+$1 WHERE return_line_id=$2")
            .bind(split).bind(l.return_line_id).execute(&mut *tx).await?;

        // 可用部分回到可用库存；次品/报废仅留痕（隔离，不参与可用量）
        if l.qty_available > 0 {
            finished_move(&mut tx, warehouse_id, style_id, color_id, size_id, "IN", l.qty_available,
                "RETURN_ACCEPT", Some(acc_id), &r.0, "退货验收可用", user.account_id()).await?;
        }

        // 应收调整候选（负数），按退货结算数量及原销售价格快照
        let amount = -(Decimal::from(split) * original_price);
        insert_candidate(&mut tx, "SALES_RETURN_ADJUST", "RETURN_ACCEPTANCE", Some(acc_id), &r.0,
            Some(l.return_line_id), "CUSTOMER", Some(customer_id), &partner_name, biz_date,
            Decimal::from(split), original_price, amount).await?;
    }

    sqlx::query("UPDATE sales_returns SET status='ACCEPTED', version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "ACCEPT_SALES_RETURN",
        "sales_returns", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;

    Ok(Json(AcceptanceResult { return_id: id, status: "ACCEPTED".into() }))
}

// ---------------------------------------------------------------------------
// 换货（关联原发货的换货记录，建立替代商品的新发货明细）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ExchangeLineInput {
    pub return_line_id: Uuid,
    pub exchange_style_id: Uuid,
    pub exchange_color_id: Uuid,
    pub exchange_size_id: Uuid,
    pub qty: i32,
    #[serde(default, with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
    #[serde(default, with = "rust_decimal::serde::str")]
    pub price_diff: Decimal,
    pub customer_confirmed: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateExchangeReq {
    pub return_id: Uuid,
    pub warehouse_id: Uuid,
    pub idempotency_key: Option<String>,
    pub lines: Vec<ExchangeLineInput>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ExchangeRow {
    pub id: Uuid,
    pub exchange_no: String,
    pub return_id: Uuid,
    pub shipment_id: Uuid,
    pub customer_id: Uuid,
    pub warehouse_id: Uuid,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

const EXCHANGE_COLS: &str = "id, exchange_no, return_id, shipment_id, customer_id, warehouse_id, status, created_at";

pub async fn create_exchange(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateExchangeReq>,
) -> AppResult<Json<ExchangeRow>> {
    require_returns_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("换货明细不能为空"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM exchanges WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let sql = format!("SELECT {EXCHANGE_COLS} FROM exchanges WHERE id=$1");
            return Ok(Json(sqlx::query_as::<_, ExchangeRow>(&sql).bind(id).fetch_one(&state.db).await?));
        }
    }

    let r = sqlx::query_as::<_, (Uuid, Uuid, String)>(
        "SELECT shipment_id, customer_id, status FROM sales_returns WHERE id=$1",
    ).bind(req.return_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("退货单不存在"))?;
    if r.2 != "ACCEPTED" {
        return Err(unprocessable("仅已验收的退货单可换货"));
    }
    let wh_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM warehouses WHERE id=$1 AND is_active)")
        .bind(req.warehouse_id).fetch_one(&mut *tx).await?;
    if !wh_ok {
        return Err(unprocessable("仓库不存在或已停用"));
    }

    let id = Uuid::new_v4();
    let exchange_no = gen_no("EX");
    sqlx::query(
        "INSERT INTO exchanges (id, exchange_no, return_id, shipment_id, customer_id, warehouse_id, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    ).bind(id).bind(&exchange_no).bind(req.return_id).bind(r.0).bind(r.1).bind(req.warehouse_id)
     .bind(req.idempotency_key.as_deref()).bind(user.account_id()).execute(&mut *tx).await?;

    for l in &req.lines {
        if l.qty <= 0 {
            return Err(unprocessable("换出数量必须为正整数"));
        }
        let rl = sqlx::query_as::<_, (i32, Uuid, Uuid, Uuid)>(
            "SELECT accepted_qty, returned_style_id, returned_color_id, returned_size_id
             FROM sales_return_lines WHERE id=$1 AND return_id=$2",
        ).bind(l.return_line_id).bind(req.return_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("退货明细不存在"))?;
        // 已换出数量
        let exchanged: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(el.qty),0) FROM exchange_lines el JOIN exchanges e ON e.id = el.exchange_id
             WHERE el.return_line_id=$1",
        ).bind(l.return_line_id).fetch_one(&mut *tx).await?;
        if exchanged as i32 + l.qty > rl.0 {
            return Err(unprocessable("换出数量不能超过已验收可换数量"));
        }
        if l.customer_confirmed.as_deref().map(str::trim).unwrap_or("").is_empty() {
            return Err(unprocessable("换货必须记录客户确认信息"));
        }

        sqlx::query(
            "INSERT INTO exchange_lines
             (exchange_id, return_line_id, returned_style_id, returned_color_id, returned_size_id,
              exchange_style_id, exchange_color_id, exchange_size_id, qty, unit_price, price_diff, customer_confirmed)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        ).bind(id).bind(l.return_line_id).bind(rl.1).bind(rl.2).bind(rl.3)
         .bind(l.exchange_style_id).bind(l.exchange_color_id).bind(l.exchange_size_id)
         .bind(l.qty).bind(l.unit_price).bind(l.price_diff).bind(l.customer_confirmed.as_deref().unwrap_or(""))
         .execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_EXCHANGE",
        "exchanges", Some(id.to_string()), None, Some(serde_json::json!({"exchange_no": exchange_no})), None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {EXCHANGE_COLS} FROM exchanges WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, ExchangeRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

/// 换货过账：按实际换出规格和仓库扣减库存，生成可追溯候选；支持分批完成。
pub async fn post_exchange(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<ExchangeRow>> {
    require_returns_write(&user)?;
    let mut tx = state.db.begin().await?;
    let e = sqlx::query_as::<_, (String, Uuid, Uuid, Uuid, String)>(
        "SELECT exchange_no, warehouse_id, customer_id, return_id, status FROM exchanges WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("换货单不存在"))?;
    if e.4 != "DRAFT" {
        return Err(unprocessable("换货单已过账"));
    }
    let (exchange_no, warehouse_id, customer_id) = (e.0.clone(), e.1, e.2);
    let partner_name: String = sqlx::query_scalar(
        "SELECT co.name FROM customers co JOIN sales_returns sr ON sr.customer_id=co.id WHERE sr.id=$1",
    ).bind(e.3).fetch_optional(&mut *tx).await?.unwrap_or_default();

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, i32, Decimal, Decimal)>(
        "SELECT id, exchange_style_id, exchange_color_id, exchange_size_id, qty, unit_price, price_diff
         FROM exchange_lines WHERE exchange_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;
    if lines.is_empty() {
        return Err(unprocessable("换货单无明细"));
    }
    let biz_date = now_beijing().date_naive();
    for (line_id, style_id, color_id, size_id, qty, unit_price, price_diff) in &lines {
        finished_move(&mut tx, warehouse_id, *style_id, *color_id, *size_id, "OUT", *qty,
            "EXCHANGE", Some(id), &exchange_no, "换货换出", user.account_id()).await?;
        // 换货新发货应收候选（按实际换出规格数量 × 确认单价）
        let amount = Decimal::from(*qty) * *unit_price;
        insert_candidate(&mut tx, "SALES_RECEIVABLE", "EXCHANGE", Some(id), &exchange_no,
            Some(*line_id), "CUSTOMER", Some(customer_id), &partner_name, biz_date,
            Decimal::from(*qty), *unit_price, amount).await?;
        // 价差单独留痕为退货调整候选
        if *price_diff != Decimal::ZERO {
            insert_candidate(&mut tx, "SALES_RETURN_ADJUST", "EXCHANGE_PRICE_DIFF", Some(id), &exchange_no,
                Some(*line_id), "CUSTOMER", Some(customer_id), &partner_name, biz_date,
                Decimal::from(*qty), *price_diff, *price_diff).await?;
        }
    }

    sqlx::query("UPDATE exchanges SET status='POSTED', posted_at=now(), version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_EXCHANGE",
        "exchanges", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {EXCHANGE_COLS} FROM exchanges WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, ExchangeRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sales-returns", get(list_returns).post(create_return))
        .route("/sales-returns/:id/receive", post(receive_return))
        .route("/sales-returns/:id/accept", post(accept_return))
        .route("/exchanges", post(create_exchange))
        .route("/exchanges/:id/post", post(post_exchange))
}
