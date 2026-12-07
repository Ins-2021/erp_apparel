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
use crate::paging::Page;
use crate::state::AppState;
use crate::util::gen_no;

// ---------------------------------------------------------------------------
// 财务来源候选（待核对；确认前不计入正式余额）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CandidateRow {
    pub id: Uuid,
    pub candidate_no: String,
    pub kind: String,
    pub source_type: String,
    pub source_no: String,
    pub partner_type: String,
    pub partner_name_snapshot: String,
    pub source_date: NaiveDate,
    #[serde(with = "rust_decimal::serde::str")]
    pub qty: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub unit_price: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

const CAND_COLS: &str = "id, candidate_no, kind, source_type, source_no, partner_type, partner_name_snapshot, \
     source_date, qty, unit_price, amount, status, created_at";

#[derive(Debug, Deserialize)]
pub struct ListCandidateQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ConfirmCandidateReq {
    pub due_date: Option<NaiveDate>,
}

#[derive(Debug, Deserialize)]
pub struct IgnoreCandidateReq {
    pub reason: String,
}

pub fn require_finance_read(user: &AuthUser) -> AppResult<()> {
    if user.permissions.finance_read || user.permissions.finance_write {
        Ok(())
    } else {
        Err(forbidden("无权查看财务数据"))
    }
}

pub fn require_finance_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.finance_write {
        Ok(())
    } else {
        Err(forbidden("无权处理财务"))
    }
}

pub async fn list_candidates(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListCandidateQuery>,
) -> AppResult<Json<Page<CandidateRow>>> {
    require_finance_read(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance_candidates
         WHERE ($1::text IS NULL OR status=$1) AND ($2::text IS NULL OR kind=$2)",
    ).bind(q.status.as_deref()).bind(q.kind.as_deref()).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {CAND_COLS} FROM finance_candidates
         WHERE ($1::text IS NULL OR status=$1) AND ($2::text IS NULL OR kind=$2)
         ORDER BY created_at DESC, id LIMIT $3 OFFSET $4"
    );
    let items = sqlx::query_as::<_, CandidateRow>(&sql)
        .bind(q.status.as_deref()).bind(q.kind.as_deref()).bind(page_size).bind(offset)
        .fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

/// 确认候选：来源日期不变；生成正式应收/应付往来项。每个来源行只能生成一次候选。
pub async fn confirm_candidate(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<ConfirmCandidateReq>,
) -> AppResult<Json<serde_json::Value>> {
    require_finance_write(&user)?;
    let mut tx = state.db.begin().await?;
    let c = sqlx::query_as::<_, (String, String, String, Option<Uuid>, String, NaiveDate, Decimal, String)>(
        "SELECT candidate_no, kind, partner_type, partner_id, partner_name_snapshot, source_date, amount, status
         FROM finance_candidates WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("财务候选不存在"))?;
    if c.7 != "PENDING" {
        return Err(unprocessable("该候选已确认或已忽略"));
    }
    let kind = if c.1.starts_with("SALES") { "AR" } else { "AP" };

    let rp_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO receivables_payables
         (id, kind, partner_type, partner_id, partner_name_snapshot, amount, source_date, due_date, source_candidate_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    ).bind(rp_id).bind(kind).bind(&c.2).bind(c.3).bind(&c.4).bind(c.6).bind(c.5).bind(req.due_date).bind(id)
     .execute(&mut *tx).await?;

    sqlx::query("UPDATE finance_candidates SET status='CONFIRMED', confirmed_by=$1, confirmed_at=now() WHERE id=$2")
        .bind(user.account_id()).bind(id).execute(&mut *tx).await?;

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CONFIRM_FINANCE_CANDIDATE",
        "finance_candidates", Some(id.to_string()), None,
        Some(serde_json::json!({"candidate_no": c.0, "kind": kind, "amount": c.6.to_string()})), None).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "receivable_payable_id": rp_id })))
}

pub async fn ignore_candidate(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<IgnoreCandidateReq>,
) -> AppResult<Json<serde_json::Value>> {
    require_finance_write(&user)?;
    if req.reason.trim().is_empty() {
        return Err(unprocessable("忽略候选必须填写原因"));
    }
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM finance_candidates WHERE id=$1 FOR UPDATE")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("财务候选不存在"))?;
    if status != "PENDING" {
        return Err(unprocessable("该候选已确认或已忽略"));
    }
    sqlx::query("UPDATE finance_candidates SET status='IGNORED', ignore_reason=$1, confirmed_by=$2, confirmed_at=now() WHERE id=$3")
        .bind(req.reason.trim()).bind(user.account_id()).bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "IGNORE_FINANCE_CANDIDATE",
        "finance_candidates", Some(id.to_string()), None, Some(serde_json::json!({"reason": req.reason})), None).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------------------------------------------------------------------------
// 应收应付往来项
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RpRow {
    pub id: Uuid,
    pub kind: String,
    pub partner_type: String,
    pub partner_id: Option<Uuid>,
    pub partner_name_snapshot: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub settled_amount: Decimal,
    pub source_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub status: String,
}

const RP_COLS: &str = "id, kind, partner_type, partner_id, partner_name_snapshot, amount, settled_amount, source_date, due_date, status";

#[derive(Debug, Deserialize)]
pub struct ListRpQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub kind: Option<String>,
    pub partner_id: Option<Uuid>,
    pub status: Option<String>,
}

pub async fn list_rp(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListRpQuery>,
) -> AppResult<Json<Page<RpRow>>> {
    require_finance_read(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM receivables_payables
         WHERE ($1::text IS NULL OR kind=$1) AND ($2::uuid IS NULL OR partner_id=$2) AND ($3::text IS NULL OR status=$3)",
    ).bind(q.kind.as_deref()).bind(q.partner_id).bind(q.status.as_deref()).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {RP_COLS} FROM receivables_payables
         WHERE ($1::text IS NULL OR kind=$1) AND ($2::uuid IS NULL OR partner_id=$2) AND ($3::text IS NULL OR status=$3)
         ORDER BY source_date DESC, id LIMIT $4 OFFSET $5"
    );
    let items = sqlx::query_as::<_, RpRow>(&sql)
        .bind(q.kind.as_deref()).bind(q.partner_id).bind(q.status.as_deref()).bind(page_size).bind(offset)
        .fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn get_rp(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<RpRow>> {
    require_finance_read(&user)?;
    let sql = format!("SELECT {RP_COLS} FROM receivables_payables WHERE id=$1");
    let row = sqlx::query_as::<_, RpRow>(&sql).bind(id).fetch_optional(&state.db).await?
        .ok_or_else(|| not_found("往来项不存在"))?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 收付款（保存即资金事实；金额必须全部分配；更正通过反向单）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct AllocationInput {
    pub rp_id: Uuid,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreatePaymentReq {
    pub direction: String, // RECEIPT | PAYMENT
    pub partner_type: String,
    pub partner_id: Option<Uuid>,
    pub amount: Decimal,
    pub occurred_on: Option<NaiveDate>,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
    pub allocations: Vec<AllocationInput>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PaymentRow {
    pub id: Uuid,
    pub payment_no: String,
    pub direction: String,
    pub partner_type: String,
    pub partner_id: Option<Uuid>,
    pub partner_name_snapshot: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    pub occurred_on: NaiveDate,
    pub reversed_payment_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

const PAYMENT_COLS: &str = "id, payment_no, direction, partner_type, partner_id, partner_name_snapshot, \
     amount, occurred_on, reversed_payment_id, created_at";

pub async fn create_payment(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreatePaymentReq>,
) -> AppResult<Json<PaymentRow>> {
    require_finance_write(&user)?;
    if !matches!(req.direction.as_str(), "RECEIPT" | "PAYMENT") {
        return Err(unprocessable("方向必须为 RECEIPT 或 PAYMENT"));
    }
    if req.amount <= Decimal::ZERO {
        return Err(unprocessable("收付款金额必须为正数"));
    }
    if req.allocations.is_empty() {
        return Err(unprocessable("收付款金额必须全部分配"));
    }
    let sum: Decimal = req.allocations.iter().map(|a| a.amount).sum();
    if sum != req.amount {
        return Err(unprocessable("分配金额之和必须等于收付款金额"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM payments WHERE payment_no=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(_id) = existing {
            tx.rollback().await?;
            return Err(conflict("重复的收付款请求"));
        }
    }

    let expected_kind = if req.direction == "RECEIPT" { "AR" } else { "AP" };
    let partner_name: String = {
        let name: Option<String> = match req.partner_type.as_str() {
            "SUPPLIER" => sqlx::query_scalar("SELECT name FROM suppliers WHERE id=$1").bind(req.partner_id).fetch_optional(&mut *tx).await?,
            "CUSTOMER" => sqlx::query_scalar("SELECT name FROM customers WHERE id=$1").bind(req.partner_id).fetch_optional(&mut *tx).await?,
            "OUTSOURCE" => sqlx::query_scalar("SELECT name FROM outsource_partners WHERE id=$1").bind(req.partner_id).fetch_optional(&mut *tx).await?,
            _ => return Err(unprocessable("往来方类型无效")),
        };
        name.unwrap_or_default()
    };

    let pid = Uuid::new_v4();
    let payment_no = gen_no(if req.direction == "RECEIPT" { "RCV" } else { "PAY" });
    let occurred_on = req.occurred_on.unwrap_or_else(|| crate::util::now_beijing().date_naive());
    sqlx::query(
        "INSERT INTO payments (id, payment_no, direction, partner_type, partner_id, partner_name_snapshot, amount, occurred_on, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
    ).bind(pid).bind(&payment_no).bind(&req.direction).bind(&req.partner_type).bind(req.partner_id)
     .bind(&partner_name).bind(req.amount).bind(occurred_on).bind(req.remark.as_deref().unwrap_or("")).bind(user.account_id())
     .execute(&mut *tx).await?;

    for a in &req.allocations {
        if a.amount <= Decimal::ZERO {
            return Err(unprocessable("分配金额必须为正数"));
        }
        let rp = sqlx::query_as::<_, (String, Option<Uuid>, Decimal, Decimal, String)>(
            "SELECT kind, partner_id, amount, settled_amount, status FROM receivables_payables WHERE id=$1 FOR UPDATE",
        ).bind(a.rp_id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("往来项不存在"))?;
        if rp.0 != expected_kind {
            return Err(unprocessable("收付款方向与往来项类型不匹配"));
        }
        if rp.1 != req.partner_id {
            return Err(unprocessable("分配往来项与往来方不一致"));
        }
        let open = rp.2 - rp.3;
        if a.amount > open {
            return Err(unprocessable("分配金额不得超过对应未结余额"));
        }
        let new_settled = rp.3 + a.amount;
        let new_status = if new_settled >= rp.2 { "SETTLED" } else { "OPEN" };
        sqlx::query("UPDATE receivables_payables SET settled_amount=$1, status=$2, updated_at=now() WHERE id=$3")
            .bind(new_settled).bind(new_status).bind(a.rp_id).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO payment_allocations (payment_id, rp_id, amount) VALUES ($1,$2,$3)")
            .bind(pid).bind(a.rp_id).bind(a.amount).execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_PAYMENT",
        "payments", Some(pid.to_string()), None,
        Some(serde_json::json!({"payment_no": payment_no, "direction": req.direction, "amount": req.amount.to_string()})), None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {PAYMENT_COLS} FROM payments WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, PaymentRow>(&sql).bind(pid).fetch_one(&state.db).await?))
}

/// 反向收付款更正：关联原单、原金额和原分配，不删除或覆盖原单。
pub async fn reverse_payment(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<PaymentRow>> {
    require_finance_write(&user)?;
    let mut tx = state.db.begin().await?;
    let p = sqlx::query_as::<_, (String, String, String, Option<Uuid>, String, Decimal, NaiveDate, Option<Uuid>)>(
        "SELECT payment_no, direction, partner_type, partner_id, partner_name_snapshot, amount, occurred_on, reversed_payment_id
         FROM payments WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("收付款不存在"))?;
    if p.7.is_some() {
        return Err(unprocessable("该收付款为反向更正单，不能再次冲正"));
    }
    let dup: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM payments WHERE reversed_payment_id=$1)")
        .bind(id).fetch_one(&mut *tx).await?;
    if dup {
        return Err(unprocessable("该收付款已生成反向单"));
    }
    let reversed_direction = if p.1 == "RECEIPT" { "PAYMENT" } else { "RECEIPT" };

    let nid = Uuid::new_v4();
    let payment_no = gen_no("REV");
    sqlx::query(
        "INSERT INTO payments (id, payment_no, direction, partner_type, partner_id, partner_name_snapshot, amount, occurred_on, remark, reversed_payment_id, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
    ).bind(nid).bind(&payment_no).bind(reversed_direction).bind(&p.2).bind(p.3).bind(&p.4).bind(p.5).bind(p.6)
     .bind(format!("冲正 {}", p.0)).bind(id).bind(user.account_id()).execute(&mut *tx).await?;

    let allocations = sqlx::query_as::<_, (Uuid, Decimal)>(
        "SELECT rp_id, amount FROM payment_allocations WHERE payment_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;
    for (rp_id, amount) in &allocations {
        let (total, settled): (Decimal, Decimal) = sqlx::query_as(
            "SELECT amount, settled_amount FROM receivables_payables WHERE id=$1 FOR UPDATE",
        ).bind(rp_id).fetch_one(&mut *tx).await?;
        let new_settled = (settled - amount).max(Decimal::ZERO);
        let new_status = if new_settled >= total { "SETTLED" } else { "OPEN" };
        sqlx::query("UPDATE receivables_payables SET settled_amount=$1, status=$2, updated_at=now() WHERE id=$3")
            .bind(new_settled).bind(new_status).bind(rp_id).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO payment_allocations (payment_id, rp_id, amount) VALUES ($1,$2,$3)")
            .bind(nid).bind(rp_id).bind(amount).execute(&mut *tx).await?;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "REVERSE_PAYMENT",
        "payments", Some(nid.to_string()), None,
        Some(serde_json::json!({"reverse_of": p.0, "payment_no": payment_no})), None).await?;
    tx.commit().await?;
    let sql = format!("SELECT {PAYMENT_COLS} FROM payments WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, PaymentRow>(&sql).bind(nid).fetch_one(&state.db).await?))
}

#[derive(Debug, Deserialize)]
pub struct ListPaymentQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub direction: Option<String>,
    pub partner_id: Option<Uuid>,
}

pub async fn list_payments(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListPaymentQuery>,
) -> AppResult<Json<Page<PaymentRow>>> {
    require_finance_read(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payments WHERE ($1::text IS NULL OR direction=$1) AND ($2::uuid IS NULL OR partner_id=$2)",
    ).bind(q.direction.as_deref()).bind(q.partner_id).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {PAYMENT_COLS} FROM payments WHERE ($1::text IS NULL OR direction=$1) AND ($2::uuid IS NULL OR partner_id=$2)
         ORDER BY created_at DESC, id LIMIT $3 OFFSET $4"
    );
    let items = sqlx::query_as::<_, PaymentRow>(&sql)
        .bind(q.direction.as_deref()).bind(q.partner_id).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

// ---------------------------------------------------------------------------
// 日常费用（形成待结应付，不表示已付款）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CreateExpenseReq {
    pub expense_date: Option<NaiveDate>,
    pub category: String,
    pub counterparty: Option<String>,
    pub summary: Option<String>,
    pub amount: Decimal,
    pub due_date: Option<NaiveDate>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ExpenseRow {
    pub id: Uuid,
    pub expense_no: String,
    pub expense_date: NaiveDate,
    pub category: String,
    pub counterparty: String,
    pub summary: String,
    #[serde(with = "rust_decimal::serde::str")]
    pub amount: Decimal,
    pub due_date: Option<NaiveDate>,
    pub status: String,
}

pub async fn create_expense(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateExpenseReq>,
) -> AppResult<Json<ExpenseRow>> {
    require_finance_write(&user)?;
    if req.amount <= Decimal::ZERO {
        return Err(unprocessable("费用金额必须为正数"));
    }
    if req.category.trim().is_empty() {
        return Err(unprocessable("费用类别不能为空"));
    }
    let id = Uuid::new_v4();
    let expense_no = gen_no("EXP");
    let expense_date = req.expense_date.unwrap_or_else(|| crate::util::now_beijing().date_naive());
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO expenses (id, expense_no, expense_date, category, counterparty, summary, amount, due_date, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    ).bind(id).bind(&expense_no).bind(expense_date).bind(req.category.trim())
     .bind(req.counterparty.as_deref().unwrap_or("")).bind(req.summary.as_deref().unwrap_or(""))
     .bind(req.amount).bind(req.due_date).bind(user.account_id()).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_EXPENSE",
        "expenses", Some(id.to_string()), None,
        Some(serde_json::json!({"expense_no": expense_no, "amount": req.amount.to_string()})), None).await?;
    tx.commit().await?;
    let row = sqlx::query_as::<_, ExpenseRow>(
        "SELECT id, expense_no, expense_date, category, counterparty, summary, amount, due_date, status FROM expenses WHERE id=$1",
    ).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub async fn list_expenses(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<PageQueryOnly>,
) -> AppResult<Json<Page<ExpenseRow>>> {
    require_finance_read(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM expenses").fetch_one(&state.db).await?;
    let items = sqlx::query_as::<_, ExpenseRow>(
        "SELECT id, expense_no, expense_date, category, counterparty, summary, amount, due_date, status
         FROM expenses ORDER BY expense_date DESC, id LIMIT $1 OFFSET $2",
    ).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

#[derive(Debug, Deserialize)]
pub struct PageQueryOnly {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ---------------------------------------------------------------------------
// 人工对账（保存快照；不修改往来余额；不可编辑删除）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CreateReconciliationReq {
    pub partner_type: String,
    pub partner_id: Option<Uuid>,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub counterparty_balance: Decimal,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ReconciliationRow {
    pub id: Uuid,
    pub reconciliation_no: String,
    pub partner_type: String,
    pub partner_id: Option<Uuid>,
    pub partner_name_snapshot: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    #[serde(with = "rust_decimal::serde::str")]
    pub opening: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub period_activity: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub period_settled: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub closing: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub counterparty_balance: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    pub diff: Decimal,
    pub created_at: DateTime<Utc>,
}

const RECON_COLS: &str = "id, reconciliation_no, partner_type, partner_id, partner_name_snapshot, period_start, period_end, \
     opening, period_activity, period_settled, closing, counterparty_balance, diff, created_at";

pub async fn create_reconciliation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateReconciliationReq>,
) -> AppResult<Json<ReconciliationRow>> {
    require_finance_write(&user)?;
    if req.period_end < req.period_start {
        return Err(unprocessable("期间结束日期不能早于开始日期"));
    }
    let mut tx = state.db.begin().await?;

    let partner_name: String = {
        let name: Option<String> = match req.partner_type.as_str() {
            "SUPPLIER" => sqlx::query_scalar("SELECT name FROM suppliers WHERE id=$1").bind(req.partner_id).fetch_optional(&mut *tx).await?,
            "CUSTOMER" => sqlx::query_scalar("SELECT name FROM customers WHERE id=$1").bind(req.partner_id).fetch_optional(&mut *tx).await?,
            "OUTSOURCE" => sqlx::query_scalar("SELECT name FROM outsource_partners WHERE id=$1").bind(req.partner_id).fetch_optional(&mut *tx).await?,
            _ => return Err(unprocessable("往来方类型无效")),
        };
        name.unwrap_or_default()
    };

    // 期初 = 期间开始前 已确认往来 减去 期间开始前已分配收付款
    let opening_activity: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount),0) FROM receivables_payables
         WHERE partner_type=$1 AND ($2::uuid IS NULL OR partner_id=$2) AND source_date < $3",
    ).bind(&req.partner_type).bind(req.partner_id).bind(req.period_start).fetch_one(&mut *tx).await?;
    let opening_settled: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(pa.amount),0) FROM payment_allocations pa
         JOIN payments p ON p.id = pa.payment_id
         JOIN receivables_payables rp ON rp.id = pa.rp_id
         WHERE rp.partner_type=$1 AND ($2::uuid IS NULL OR rp.partner_id=$2) AND p.occurred_on < $3",
    ).bind(&req.partner_type).bind(req.partner_id).bind(req.period_start).fetch_one(&mut *tx).await?;
    let opening = opening_activity - opening_settled;

    // 期间往来
    let period_activity: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount),0) FROM receivables_payables
         WHERE partner_type=$1 AND ($2::uuid IS NULL OR partner_id=$2) AND source_date >= $3 AND source_date <= $4",
    ).bind(&req.partner_type).bind(req.partner_id).bind(req.period_start).bind(req.period_end).fetch_one(&mut *tx).await?;

    // 期间收付款
    let period_settled: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(pa.amount),0) FROM payment_allocations pa
         JOIN payments p ON p.id = pa.payment_id
         JOIN receivables_payables rp ON rp.id = pa.rp_id
         WHERE rp.partner_type=$1 AND ($2::uuid IS NULL OR rp.partner_id=$2) AND p.occurred_on >= $3 AND p.occurred_on <= $4",
    ).bind(&req.partner_type).bind(req.partner_id).bind(req.period_start).bind(req.period_end).fetch_one(&mut *tx).await?;

    let closing = opening + period_activity - period_settled;
    let diff = closing - req.counterparty_balance;

    let id = Uuid::new_v4();
    let reconciliation_no = gen_no("RCN");
    let snapshot = serde_json::json!({
        "opening": opening.to_string(),
        "period_activity": period_activity.to_string(),
        "period_settled": period_settled.to_string(),
        "closing": closing.to_string(),
        "counterparty_balance": req.counterparty_balance.to_string(),
        "diff": diff.to_string(),
    });
    sqlx::query(
        "INSERT INTO reconciliations
         (id, reconciliation_no, partner_type, partner_id, partner_name_snapshot, period_start, period_end,
          opening, period_activity, period_settled, closing, counterparty_balance, diff, snapshot, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)",
    ).bind(id).bind(&reconciliation_no).bind(&req.partner_type).bind(req.partner_id).bind(&partner_name)
     .bind(req.period_start).bind(req.period_end).bind(opening).bind(period_activity).bind(period_settled)
     .bind(closing).bind(req.counterparty_balance).bind(diff).bind(snapshot).bind(user.account_id())
     .execute(&mut *tx).await?;

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_RECONCILIATION",
        "reconciliations", Some(id.to_string()), None, Some(serde_json::json!({"reconciliation_no": reconciliation_no})), None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {RECON_COLS} FROM reconciliations WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, ReconciliationRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

pub async fn list_reconciliations(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<PageQueryOnly>,
) -> AppResult<Json<Page<ReconciliationRow>>> {
    require_finance_read(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM reconciliations").fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {RECON_COLS} FROM reconciliations ORDER BY created_at DESC, id LIMIT $1 OFFSET $2"
    );
    let items = sqlx::query_as::<_, ReconciliationRow>(&sql).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/finance/candidates", get(list_candidates))
        .route("/finance/candidates/:id/confirm", post(confirm_candidate))
        .route("/finance/candidates/:id/ignore", post(ignore_candidate))
        .route("/finance/receivables-payables", get(list_rp))
        .route("/finance/receivables-payables/:id", get(get_rp))
        .route("/finance/payments", get(list_payments).post(create_payment))
        .route("/finance/payments/:id/reverse", post(reverse_payment))
        .route("/finance/expenses", get(list_expenses).post(create_expense))
        .route("/finance/reconciliations", get(list_reconciliations).post(create_reconciliation))
}
