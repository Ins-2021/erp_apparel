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
use crate::modules::inventory::material_move;
use crate::modules::purchase::insert_candidate;
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{gen_no, now_beijing};

// ---------------------------------------------------------------------------
// 外协加工单（每张单处理一种物料）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct OutsourceOrderRow {
    pub id: Uuid,
    pub order_no: String,
    pub production_order_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
    pub partner_name_snapshot: String,
    pub material_id: Uuid,
    pub material_code_snapshot: String,
    pub material_name_snapshot: String,
    pub unit_snapshot: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
    pub status: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const OO_COLS: &str = "id, order_no, production_order_id, partner_id, partner_name_snapshot, material_id, \
     material_code_snapshot, material_name_snapshot, unit_snapshot, unit_price, status, version, created_at";

#[derive(Debug, Deserialize)]
pub struct CreateOutsourceOrderReq {
    pub production_order_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
    pub material_id: Uuid,
    #[serde(default, with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListOutsourceQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
}

pub fn require_outsource_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.outsource_write {
        Ok(())
    } else {
        Err(forbidden("无权操作外协"))
    }
}

/// 某外协单的在外数量 = 已过账发出 - 已过账(合格+次品)。短少不减少在外数量。
async fn in_transit_qty(conn: &mut sqlx::PgConnection, order_id: Uuid) -> AppResult<Decimal> {
    let issued: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(qty),0) FROM outsource_issues WHERE outsource_order_id=$1 AND status='POSTED'",
    ).bind(order_id).fetch_one(&mut *conn).await?;
    let received: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(ok_qty+defect_qty),0) FROM outsource_receipts WHERE outsource_order_id=$1 AND status='POSTED'",
    ).bind(order_id).fetch_one(&mut *conn).await?;
    Ok(issued - received)
}

pub async fn list_orders(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListOutsourceQuery>,
) -> AppResult<Json<Page<OutsourceOrderRow>>> {
    require_outsource_write(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outsource_orders WHERE ($1::text IS NULL OR status=$1)",
    ).bind(q.status.as_deref()).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {OO_COLS} FROM outsource_orders WHERE ($1::text IS NULL OR status=$1)
         ORDER BY created_at DESC, id LIMIT $2 OFFSET $3"
    );
    let items = sqlx::query_as::<_, OutsourceOrderRow>(&sql)
        .bind(q.status.as_deref()).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn create_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateOutsourceOrderReq>,
) -> AppResult<Json<OutsourceOrderRow>> {
    require_outsource_write(&user)?;
    if req.unit_price < Decimal::ZERO {
        return Err(unprocessable("外协单价不能为负"));
    }
    let m = sqlx::query_as::<_, (String, String, String, bool)>(
        "SELECT code, name, unit, is_active FROM materials WHERE id=$1",
    ).bind(req.material_id).fetch_optional(&state.db).await?
     .ok_or_else(|| not_found("物料不存在"))?;
    if !m.3 {
        return Err(unprocessable("物料已停用，不能用于新单"));
    }
    let partner_name: String = match req.partner_id {
        Some(pid) => sqlx::query_scalar("SELECT name FROM outsource_partners WHERE id=$1")
            .bind(pid).fetch_optional(&state.db).await?.ok_or_else(|| not_found("外协加工方不存在"))?,
        None => String::new(),
    };

    let id = Uuid::new_v4();
    let order_no = gen_no("OS");
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO outsource_orders
         (id, order_no, production_order_id, partner_id, partner_name_snapshot, material_id,
          material_code_snapshot, material_name_snapshot, unit_snapshot, unit_price, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
    ).bind(id).bind(&order_no).bind(req.production_order_id).bind(req.partner_id).bind(&partner_name)
     .bind(req.material_id).bind(&m.0).bind(&m.1).bind(&m.2).bind(req.unit_price)
     .bind(req.remark.as_deref().unwrap_or("")).bind(user.account_id())
     .execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_OUTSOURCE_ORDER",
        "outsource_orders", Some(id.to_string()), None, Some(serde_json::json!({"order_no": order_no})), None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {OO_COLS} FROM outsource_orders WHERE id=$1");
    let row = sqlx::query_as::<_, OutsourceOrderRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 外协发出（显式过账，扣减材料库存并使物料处于在外加工）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct IssueReq {
    pub outsource_order_id: Uuid,
    pub warehouse_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct OutsourceIssueRow {
    pub id: Uuid,
    pub issue_no: String,
    pub outsource_order_id: Uuid,
    pub warehouse_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

pub async fn create_issue(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<IssueReq>,
) -> AppResult<Json<OutsourceIssueRow>> {
    require_outsource_write(&user)?;
    if req.qty <= Decimal::ZERO {
        return Err(unprocessable("外协发出数量必须为正数"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM outsource_issues WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let row = sqlx::query_as::<_, OutsourceIssueRow>(
                "SELECT id, issue_no, outsource_order_id, warehouse_id, qty, status, created_at FROM outsource_issues WHERE id=$1",
            ).bind(id).fetch_one(&state.db).await?;
            return Ok(Json(row));
        }
    }

    let oo = sqlx::query_as::<_, (String, Uuid, String)>(
        "SELECT order_no, material_id, status FROM outsource_orders WHERE id=$1 FOR UPDATE",
    ).bind(req.outsource_order_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("外协单不存在"))?;
    if oo.2 == "CLOSED" {
        return Err(unprocessable("外协单已关闭，不能继续发出"));
    }
    let wh_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM warehouses WHERE id=$1 AND is_active)")
        .bind(req.warehouse_id).fetch_one(&mut *tx).await?;
    if !wh_ok {
        return Err(unprocessable("仓库不存在或已停用"));
    }

    let id = Uuid::new_v4();
    let issue_no = gen_no("OSI");
    // 显式过账：扣减材料库存，记录在外加工
    material_move(&mut tx, req.warehouse_id, oo.1, "OUT", req.qty,
        "OUTSOURCE_ISSUE", Some(id), &issue_no, "外协发出", user.account_id()).await?;

    sqlx::query(
        "INSERT INTO outsource_issues (id, issue_no, outsource_order_id, warehouse_id, qty, status, idempotency_key, created_by, posted_at)
         VALUES ($1,$2,$3,$4,$5,'POSTED',$6,$7,now())",
    ).bind(id).bind(&issue_no).bind(req.outsource_order_id).bind(req.warehouse_id).bind(req.qty)
     .bind(req.idempotency_key.as_deref()).bind(user.account_id()).execute(&mut *tx).await?;

    sqlx::query("UPDATE outsource_orders SET status='ISSUED', version=version+1, updated_at=now() WHERE id=$1 AND status='DRAFT'")
        .bind(req.outsource_order_id).execute(&mut *tx).await?;

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_OUTSOURCE_ISSUE",
        "outsource_orders", Some(req.outsource_order_id.to_string()), None,
        Some(serde_json::json!({"issue_no": issue_no, "qty": req.qty.to_string()})), None).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, OutsourceIssueRow>(
        "SELECT id, issue_no, outsource_order_id, warehouse_id, qty, status, created_at FROM outsource_issues WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 外协收货（合格/次品/短少；合格回可用库存，次品进入待处理）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ReceiptReq {
    pub outsource_order_id: Uuid,
    pub warehouse_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub ok_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub defect_qty: Decimal,
    #[serde(default, with = "rust_decimal::serde::str")]
    pub shortage_qty: Decimal,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct OutsourceReceiptRow {
    pub id: Uuid,
    pub receipt_no: String,
    pub outsource_order_id: Uuid,
    pub warehouse_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub ok_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub defect_qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub shortage_qty: Decimal,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

pub async fn create_receipt(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<ReceiptReq>,
) -> AppResult<Json<OutsourceReceiptRow>> {
    require_outsource_write(&user)?;
    if req.ok_qty < Decimal::ZERO || req.defect_qty < Decimal::ZERO || req.shortage_qty < Decimal::ZERO {
        return Err(unprocessable("外协收货数量不能为负"));
    }
    if req.ok_qty + req.defect_qty <= Decimal::ZERO && req.shortage_qty <= Decimal::ZERO {
        return Err(unprocessable("收货数量不能全为零"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM outsource_receipts WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let row = sqlx::query_as::<_, OutsourceReceiptRow>(
                "SELECT id, receipt_no, outsource_order_id, warehouse_id, ok_qty, defect_qty, shortage_qty, status, created_at
                 FROM outsource_receipts WHERE id=$1").bind(id).fetch_one(&state.db).await?;
            return Ok(Json(row));
        }
    }

    let oo = sqlx::query_as::<_, (String, Uuid, String, Decimal)>(
        "SELECT order_no, material_id, unit_snapshot, unit_price FROM outsource_orders WHERE id=$1 FOR UPDATE",
    ).bind(req.outsource_order_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("外协单不存在"))?;
    if oo.2 != "ISSUED" {
        return Err(unprocessable("仅已发出的外协单可收货"));
    }
    let wh_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM warehouses WHERE id=$1 AND is_active)")
        .bind(req.warehouse_id).fetch_one(&mut *tx).await?;
    if !wh_ok {
        return Err(unprocessable("仓库不存在或已停用"));
    }

    let in_transit = in_transit_qty(&mut tx, req.outsource_order_id).await?;
    if req.ok_qty + req.defect_qty > in_transit {
        return Err(unprocessable("合格数与次品数之和不得超过在外数量"));
    }

    let id = Uuid::new_v4();
    let receipt_no = gen_no("OSR");

    // 合格品回到可用库存
    if req.ok_qty > Decimal::ZERO {
        material_move(&mut tx, req.warehouse_id, oo.1, "IN", req.ok_qty,
            "OUTSOURCE_RECEIPT", Some(id), &receipt_no, "外协合格收货", user.account_id()).await?;
    }
    // 次品进入独立待处理状态
    if req.defect_qty > Decimal::ZERO {
        sqlx::query(
            "INSERT INTO outsource_defects (outsource_order_id, receipt_id, material_id, qty, status)
             VALUES ($1,$2,$3,$4,'PENDING')",
        ).bind(req.outsource_order_id).bind(id).bind(oo.1).bind(req.defect_qty)
         .execute(&mut *tx).await?;
    }

    sqlx::query(
        "INSERT INTO outsource_receipts
         (id, receipt_no, outsource_order_id, warehouse_id, ok_qty, defect_qty, shortage_qty, status, idempotency_key, created_by, posted_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,'POSTED',$8,$9,now())",
    ).bind(id).bind(&receipt_no).bind(req.outsource_order_id).bind(req.warehouse_id)
     .bind(req.ok_qty).bind(req.defect_qty).bind(req.shortage_qty)
     .bind(req.idempotency_key.as_deref()).bind(user.account_id()).execute(&mut *tx).await?;

    // 仅合格收货生成待核对外协应付；次品与短少不生成
    if req.ok_qty > Decimal::ZERO {
        let amount = req.ok_qty * oo.3;
        let material_code: String = sqlx::query_scalar("SELECT code FROM materials WHERE id=$1")
            .bind(oo.1).fetch_one(&mut *tx).await?;
        insert_candidate(&mut tx, "OUTSOURCE_PAYABLE", "OUTSOURCE_RECEIPT", Some(id), &receipt_no,
            Some(id), "OUTSOURCE", None, &format!("{}", oo.0), now_beijing().date_naive(),
            req.ok_qty, oo.3, amount).await?;
        let _ = material_code;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_OUTSOURCE_RECEIPT",
        "outsource_orders", Some(req.outsource_order_id.to_string()), None,
        Some(serde_json::json!({"receipt_no": receipt_no, "ok_qty": req.ok_qty.to_string(),
            "defect_qty": req.defect_qty.to_string(), "shortage_qty": req.shortage_qty.to_string()})), None).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, OutsourceReceiptRow>(
        "SELECT id, receipt_no, outsource_order_id, warehouse_id, ok_qty, defect_qty, shortage_qty, status, created_at
         FROM outsource_receipts WHERE id=$1").bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 次品处理（退回外协返工 / 转厂内返工）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DefectRow {
    pub id: Uuid,
    pub outsource_order_id: Uuid,
    pub material_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub handled_qty: Decimal,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct HandleDefectReq {
    pub handling_type: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
    pub result: Option<String>,
}

pub async fn list_defects(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> AppResult<Json<Vec<DefectRow>>> {
    require_outsource_write(&user)?;
    let rows = sqlx::query_as::<_, DefectRow>(
        "SELECT id, outsource_order_id, material_id, qty, handled_qty, status FROM outsource_defects ORDER BY created_at DESC",
    ).fetch_all(&state.db).await?;
    Ok(Json(rows))
}

pub async fn handle_defect(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<HandleDefectReq>,
) -> AppResult<Json<DefectRow>> {
    require_outsource_write(&user)?;
    if !matches!(req.handling_type.as_str(), "RETURN_OUTSOURCE" | "INHOUSE_REWORK") {
        return Err(unprocessable("处理方式必须为 RETURN_OUTSOURCE 或 INHOUSE_REWORK"));
    }
    if req.qty <= Decimal::ZERO {
        return Err(unprocessable("处理数量必须为正数"));
    }
    let mut tx = state.db.begin().await?;
    let d = sqlx::query_as::<_, (Decimal, Decimal, String)>(
        "SELECT qty, handled_qty, status FROM outsource_defects WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("次品记录不存在"))?;
    if d.2 == "HANDLED" {
        return Err(unprocessable("该次品已处理完毕"));
    }
    if d.1 + req.qty > d.0 {
        return Err(unprocessable("处理数量不能超过待处理次品数量"));
    }
    let new_handled = d.1 + req.qty;
    let new_status = if new_handled >= d.0 { "HANDLED" } else { "PENDING" };
    sqlx::query("UPDATE outsource_defects SET handled_qty=$1, status=$2 WHERE id=$3")
        .bind(new_handled).bind(new_status).bind(id).execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO outsource_defect_handlings (defect_id, handling_type, qty, result, created_by) VALUES ($1,$2,$3,$4,$5)",
    ).bind(id).bind(&req.handling_type).bind(req.qty).bind(req.result.as_deref().unwrap_or("")).bind(user.account_id())
     .execute(&mut *tx).await?;

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "HANDLE_OUTSOURCE_DEFECT",
        "outsource_defects", Some(id.to_string()), None,
        Some(serde_json::json!({"handling_type": req.handling_type, "qty": req.qty.to_string()})), None).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, DefectRow>(
        "SELECT id, outsource_order_id, material_id, qty, handled_qty, status FROM outsource_defects WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/outsource-orders", get(list_orders).post(create_order))
        .route("/outsource-issues", post(create_issue))
        .route("/outsource-receipts", post(create_receipt))
        .route("/outsource-defects", get(list_defects))
        .route("/outsource-defects/:id/handle", post(handle_defect))
}
