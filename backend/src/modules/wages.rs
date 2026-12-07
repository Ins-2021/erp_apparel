use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Months, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{conflict, forbidden, not_found, unprocessable, AppResult};
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{gen_no, month_has_ended, parse_month_start};
use crate::audit;

// ---------------------------------------------------------------------------
// 计件单价
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PieceRateRow {
    pub id: Uuid,
    pub style_id: Uuid,
    pub process_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    pub effective_from: DateTime<Utc>,
    pub zero_confirmed: bool,
    pub remark: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateRateReq {
    pub style_id: Uuid,
    pub process_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    pub effective_from: DateTime<Utc>,
    #[serde(default)]
    pub zero_confirmed: bool,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListRatesQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub style_id: Option<Uuid>,
    pub process_id: Option<Uuid>,
}

pub async fn list_rates(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListRatesQuery>,
) -> AppResult<Json<Page<PieceRateRow>>> {
    if !(user.permissions.wage_read || user.permissions.wage_manage) {
        return Err(forbidden("无权查看计件单价"));
    }
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM piece_rates
         WHERE ($1::uuid IS NULL OR style_id=$1) AND ($2::uuid IS NULL OR process_id=$2)",
    ).bind(q.style_id).bind(q.process_id).fetch_one(&state.db).await?;

    let items = sqlx::query_as::<_, PieceRateRow>(
        "SELECT id, style_id, process_id, amount, effective_from, zero_confirmed, remark, created_at
         FROM piece_rates
         WHERE ($1::uuid IS NULL OR style_id=$1) AND ($2::uuid IS NULL OR process_id=$2)
         ORDER BY effective_from DESC, created_at DESC LIMIT $3 OFFSET $4",
    ).bind(q.style_id).bind(q.process_id).bind(page_size).bind(offset)
     .fetch_all(&state.db).await?;

    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn create_rate(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateRateReq>,
) -> AppResult<Json<PieceRateRow>> {
    if !user.permissions.wage_manage {
        return Err(forbidden("无权维护计件单价"));
    }
    if req.amount < Decimal::ZERO {
        return Err(unprocessable("单价不能为负"));
    }
    if req.amount == Decimal::ZERO && !req.zero_confirmed {
        return Err(unprocessable("零元单价须明确确认"));
    }
    let style_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM styles WHERE id=$1)")
        .bind(req.style_id).fetch_one(&state.db).await?;
    if !style_ok {
        return Err(not_found("款号不存在"));
    }
    let process_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM processes WHERE id=$1)")
        .bind(req.process_id).fetch_one(&state.db).await?;
    if !process_ok {
        return Err(not_found("工序不存在"));
    }

    let id = Uuid::new_v4();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO piece_rates (id, style_id, process_id, amount, effective_from, zero_confirmed, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    ).bind(id).bind(req.style_id).bind(req.process_id).bind(req.amount).bind(req.effective_from)
     .bind(req.zero_confirmed).bind(req.remark.as_deref().unwrap_or("")).bind(user.account_id())
     .execute(&mut *tx).await?;
    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "CREATE_PIECE_RATE",
        "piece_rates", Some(id.to_string()), None,
        Some(serde_json::json!({
            "style_id": req.style_id, "process_id": req.process_id,
            "amount": req.amount.to_string(), "effective_from": req.effective_from
        })), None,
    ).await?;
    tx.commit().await?;

    let row = sqlx::query_as::<_, PieceRateRow>(
        "SELECT id, style_id, process_id, amount, effective_from, zero_confirmed, remark, created_at
         FROM piece_rates WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 月度结算
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SettlementRow {
    pub id: Uuid,
    pub settlement_no: String,
    pub month: String,
    pub status: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub total_amount: Decimal,
    pub item_count: i32,
    pub generated_at: Option<DateTime<Utc>>,
    pub locked_at: Option<DateTime<Utc>>,
    pub version: i32,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SettlementItemRow {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub employee_no_snapshot: String,
    pub employee_name_snapshot: String,
    pub style_no_snapshot: String,
    pub process_name_snapshot: String,
    pub ok_qty: i32,
    #[serde(with = "rust_decimal::serde::str")]
    pub rate_amount: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SupplementRow {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub employee_name_snapshot: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct SettlementDetail {
    #[serde(flatten)]
    pub settlement: SettlementRow,
    pub items: Vec<SettlementItemRow>,
    pub supplements: Vec<SupplementRow>,
}

const SETTLEMENT_COLS: &str = "id, settlement_no, month, status, total_amount, item_count, generated_at, locked_at, version";

#[derive(Debug, Deserialize)]
pub struct GenerateSettlementReq {
    pub month: String, // YYYY-MM
}

#[derive(Debug, Deserialize)]
pub struct VersionReq {
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct SupplementReq {
    pub employee_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct ListSettlementsQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
}

fn require_wage_read(user: &AuthUser) -> AppResult<()> {
    if user.permissions.wage_read || user.permissions.wage_manage {
        Ok(())
    } else {
        Err(forbidden("无权查看工资"))
    }
}

pub async fn list_settlements(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListSettlementsQuery>,
) -> AppResult<Json<Page<SettlementRow>>> {
    require_wage_read(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM wage_settlements WHERE ($1::text IS NULL OR status=$1)",
    ).bind(q.status.as_deref()).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {SETTLEMENT_COLS} FROM wage_settlements
         WHERE ($1::text IS NULL OR status=$1)
         ORDER BY month DESC LIMIT $2 OFFSET $3"
    );
    let items = sqlx::query_as::<_, SettlementRow>(&sql)
        .bind(q.status.as_deref()).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn get_settlement(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<SettlementDetail>> {
    require_wage_read(&user)?;
    let sql = format!("SELECT {SETTLEMENT_COLS} FROM wage_settlements WHERE id=$1");
    let settlement = sqlx::query_as::<_, SettlementRow>(&sql)
        .bind(id).fetch_optional(&state.db).await?
        .ok_or_else(|| not_found("结算单不存在"))?;
    let items = sqlx::query_as::<_, SettlementItemRow>(
        "SELECT id, employee_id, employee_no_snapshot, employee_name_snapshot, style_no_snapshot,
                process_name_snapshot, ok_qty, rate_amount, amount
         FROM wage_settlement_items WHERE settlement_id=$1
         ORDER BY employee_name_snapshot, style_no_snapshot, process_name_snapshot",
    ).bind(id).fetch_all(&state.db).await?;
    let supplements = sqlx::query_as::<_, SupplementRow>(
        "SELECT id, employee_id, employee_name_snapshot, amount, reason, created_at
         FROM wage_supplements WHERE settlement_id=$1 ORDER BY created_at",
    ).bind(id).fetch_all(&state.db).await?;
    Ok(Json(SettlementDetail { settlement, items, supplements }))
}

pub async fn generate_settlement(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<GenerateSettlementReq>,
) -> AppResult<Json<SettlementDetail>> {
    if !user.permissions.wage_manage {
        return Err(forbidden("无权生成工资结算"));
    }
    let month = req.month.trim().to_string();
    if !month_has_ended(&month) {
        return Err(unprocessable("仅可结算已结束的自然月"));
    }
    let start = parse_month_start(&month).ok_or_else(|| unprocessable("月份格式应为 YYYY-MM"))?;
    let start_utc = start.with_timezone(&Utc);
    let end_utc = start.checked_add_months(Months::new(1))
        .ok_or_else(|| unprocessable("月份超出范围"))?
        .with_timezone(&Utc);

    let mut tx = state.db.begin().await?;

    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM wage_settlements WHERE month=$1)")
        .bind(&month).fetch_one(&mut *tx).await?;
    if exists {
        return Err(conflict("该月已生成结算单"));
    }

    // 该月不得存在待审核报工
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM work_reports WHERE occurred_at >= $1 AND occurred_at < $2 AND status='PENDING')",
    ).bind(start_utc).bind(end_utc).fetch_one(&mut *tx).await?;
    if pending {
        return Err(unprocessable("该月存在待审核报工，不能生成结算"));
    }

    // 有正合格数量的报工不得缺少已确认单价
    let missing_price: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM work_reports
         WHERE occurred_at >= $1 AND occurred_at < $2 AND status='REVIEWED'
           AND review_qty_ok > 0 AND rate_amount IS NULL)",
    ).bind(start_utc).bind(end_utc).fetch_one(&mut *tx).await?;
    if missing_price {
        return Err(unprocessable("存在缺少单价的合格报工，请先确认单价"));
    }

    // 汇总：仅该月已审核报工的合格数量；按员工 × 款号 × 工序 × 单价 分组
    let rows = sqlx::query_as::<_, (Uuid, String, String, Option<Uuid>, String, Option<Uuid>, String, Decimal, i64)>(
        "SELECT wr.employee_id, wr.employee_no_snapshot, wr.employee_name_snapshot,
                po.style_id, po.style_no_snapshot, wr.process_id, wr.process_name_snapshot,
                wr.rate_amount, SUM(wr.review_qty_ok)::bigint
         FROM work_reports wr
         JOIN production_orders po ON po.id = wr.production_order_id
         WHERE wr.occurred_at >= $1 AND wr.occurred_at < $2
           AND wr.status='REVIEWED' AND wr.review_qty_ok > 0 AND wr.rate_amount IS NOT NULL
         GROUP BY wr.employee_id, wr.employee_no_snapshot, wr.employee_name_snapshot,
                  po.style_id, po.style_no_snapshot, wr.process_id, wr.process_name_snapshot, wr.rate_amount
         ORDER BY wr.employee_name_snapshot",
    ).bind(start_utc).bind(end_utc).fetch_all(&mut *tx).await?;

    if rows.is_empty() {
        return Err(unprocessable("该月没有可结算的合格报工，空月份不生成结算"));
    }

    let settlement_id = Uuid::new_v4();
    let settlement_no = gen_no("WS");
    let mut total = Decimal::ZERO;

    // 先汇总金额，再先落父单、后落明细，满足 settlement_id 外键约束。
    let mut items = Vec::with_capacity(rows.len());
    for (employee_id, emp_no, emp_name, style_id, style_no, process_id, process_name, rate, ok_qty) in &rows {
        let ok = *ok_qty as i32;
        let amount = (*rate) * Decimal::from(ok);
        total += amount;
        items.push((employee_id, emp_no, emp_name, style_id, style_no, process_id, process_name, *rate, ok, amount));
    }

    sqlx::query(
        "INSERT INTO wage_settlements
         (id, settlement_no, month, status, total_amount, item_count, generated_by, generated_at)
         VALUES ($1,$2,$3,'PENDING_REVIEW',$4,$5,$6,now())",
    ).bind(settlement_id).bind(&settlement_no).bind(&month)
     .bind(total).bind(rows.len() as i32).bind(user.account_id())
     .execute(&mut *tx).await?;

    for (employee_id, emp_no, emp_name, style_id, style_no, process_id, process_name, rate, ok, amount) in items {
        sqlx::query(
            "INSERT INTO wage_settlement_items
             (settlement_id, employee_id, employee_no_snapshot, employee_name_snapshot,
              style_id, style_no_snapshot, process_id, process_name_snapshot, ok_qty, rate_amount, amount)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        ).bind(settlement_id).bind(employee_id).bind(emp_no).bind(emp_name)
         .bind(style_id).bind(style_no).bind(process_id).bind(process_name)
         .bind(ok).bind(rate).bind(amount)
         .execute(&mut *tx).await?;
    }

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "GENERATE_WAGE_SETTLEMENT",
        "wage_settlements", Some(settlement_id.to_string()), None,
        Some(serde_json::json!({"month": month, "total": total.to_string(), "items": rows.len()})), None,
    ).await?;
    tx.commit().await?;

    get_settlement(State(state), Extension(user), Path(settlement_id)).await
}

pub async fn lock_settlement(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<VersionReq>,
) -> AppResult<Json<SettlementDetail>> {
    if !user.permissions.wage_manage {
        return Err(forbidden("无权限审核锁定结算"));
    }
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE wage_settlements SET status='LOCKED', locked_by=$1, locked_at=now(), version=version+1
         WHERE id=$2 AND version=$3 AND status='PENDING_REVIEW'",
    ).bind(user.account_id()).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("结算单状态已变化，无法锁定"));
    }
    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "LOCK_WAGE_SETTLEMENT",
        "wage_settlements", Some(id.to_string()), None, None, None,
    ).await?;
    tx.commit().await?;
    get_settlement(State(state), Extension(user), Path(id)).await
}

/// 锁定后差异使用关联原结算的员工补差单更正（可正可负，原结算金额不变）。
pub async fn add_supplement(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<SupplementReq>,
) -> AppResult<Json<SettlementDetail>> {
    if !user.permissions.wage_manage {
        return Err(forbidden("无权限登记补差"));
    }
    if req.reason.trim().is_empty() {
        return Err(unprocessable("补差必须填写原因"));
    }
    if req.amount == Decimal::ZERO {
        return Err(unprocessable("补差金额不能为 0"));
    }
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM wage_settlements WHERE id=$1")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("结算单不存在"))?;
    if status != "LOCKED" {
        return Err(unprocessable("仅已锁定的结算单可登记补差"));
    }
    let emp_name: String = sqlx::query_scalar("SELECT name FROM employees WHERE id=$1")
        .bind(req.employee_id).fetch_optional(&mut *tx).await?
        .ok_or_else(|| not_found("员工不存在"))?;

    sqlx::query(
        "INSERT INTO wage_supplements (settlement_id, employee_id, employee_name_snapshot, amount, reason, created_by)
         VALUES ($1,$2,$3,$4,$5,$6)",
    ).bind(id).bind(req.employee_id).bind(&emp_name).bind(req.amount).bind(req.reason.trim()).bind(user.account_id())
     .execute(&mut *tx).await?;

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "ADD_WAGE_SUPPLEMENT",
        "wage_settlements", Some(id.to_string()), None,
        Some(serde_json::json!({
            "employee_id": req.employee_id, "amount": req.amount.to_string(), "reason": req.reason
        })), None,
    ).await?;
    tx.commit().await?;
    get_settlement(State(state), Extension(user), Path(id)).await
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/piece-rates", get(list_rates).post(create_rate))
        .route("/wage-settlements", get(list_settlements))
        .route("/wage-settlements/generate", post(generate_settlement))
        .route("/wage-settlements/:id", get(get_settlement))
        .route("/wage-settlements/:id/lock", post(lock_settlement))
        .route("/wage-settlements/:id/supplements", post(add_supplement))
}
