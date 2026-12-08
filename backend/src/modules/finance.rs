use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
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
use crate::timeutil;

// ============ 应收 / 应付 ============

#[derive(Deserialize)]
pub struct ReceivableQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
    customer_id: Option<Uuid>,
}

pub async fn list_receivables(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReceivableQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_finance,
            user.permissions.view_all_data,
            user.permissions.confirm_finance,
        ],
        "查看应收",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM receivables r
         JOIN customers c ON c.id = r.customer_id
         WHERE ($1::text IS NULL OR r.status = $1)
           AND ($2::uuid IS NULL OR r.customer_id = $2)
           AND ($3::text IS NULL OR r.doc_no ILIKE $3 OR c.name ILIKE $3 OR r.source_type ILIKE $3)",
    )
    .bind(&q.status)
    .bind(q.customer_id)
    .bind(&kw)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', r.id, 'doc_no', r.doc_no,
            'customer_id', r.customer_id, 'customer_name', c.name,
            'source_type', r.source_type, 'source_id', r.source_id,
            'amount', r.amount::text, 'settled_amount', r.settled_amount::text,
            'status', r.status, 'remark', r.remark, 'created_at', r.created_at
         ) AS data
         FROM receivables r
         JOIN customers c ON c.id = r.customer_id
         WHERE ($1::text IS NULL OR r.status = $1)
           AND ($2::uuid IS NULL OR r.customer_id = $2)
           AND ($3::text IS NULL OR r.doc_no ILIKE $3 OR c.name ILIKE $3 OR r.source_type ILIKE $3)
         ORDER BY r.created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(&q.status)
    .bind(q.customer_id)
    .bind(&kw)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct PayableQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
    supplier_id: Option<Uuid>,
}

pub async fn list_payables(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<PayableQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_finance,
            user.permissions.view_all_data,
            user.permissions.confirm_finance,
        ],
        "查看应付",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM payables p
         JOIN suppliers s ON s.id = p.supplier_id
         WHERE ($1::text IS NULL OR p.status = $1)
           AND ($2::uuid IS NULL OR p.supplier_id = $2)
           AND ($3::text IS NULL OR p.doc_no ILIKE $3 OR s.name ILIKE $3 OR p.source_type ILIKE $3)",
    )
    .bind(&q.status)
    .bind(q.supplier_id)
    .bind(&kw)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', p.id, 'doc_no', p.doc_no,
            'supplier_id', p.supplier_id, 'supplier_name', s.name,
            'source_type', p.source_type, 'source_id', p.source_id,
            'amount', p.amount::text, 'settled_amount', p.settled_amount::text,
            'status', p.status, 'remark', p.remark, 'created_at', p.created_at
         ) AS data
         FROM payables p
         JOIN suppliers s ON s.id = p.supplier_id
         WHERE ($1::text IS NULL OR p.status = $1)
           AND ($2::uuid IS NULL OR p.supplier_id = $2)
           AND ($3::text IS NULL OR p.doc_no ILIKE $3 OR s.name ILIKE $3 OR p.source_type ILIKE $3)
         ORDER BY p.created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(&q.status)
    .bind(q.supplier_id)
    .bind(&kw)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct CreateReceivableReq {
    pub customer_id: Uuid,
    pub source_type: String,
    pub amount: Decimal,
    pub remark: Option<String>,
}

pub async fn create_receivable(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateReceivableReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.confirm_finance, "应收确认")?;
    if req.amount <= Decimal::ZERO {
        return Err(AppError::BadRequest("应收金额必须大于 0".into()));
    }
    let mut tx = state.db.begin().await?;
    let doc_no = docno::next_no(&mut tx, "AR").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO receivables (doc_no, customer_id, source_type, amount, status, remark, created_by)
         VALUES ($1,$2,$3,$4,'OPEN',$5,$6) RETURNING id",
    )
    .bind(&doc_no)
    .bind(req.customer_id)
    .bind(req.source_type.trim())
    .bind(req.amount)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "receivable",
        Some(&id.to_string()),
        json!({ "doc_no": doc_no, "amount": req.amount.to_string() }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "doc_no": doc_no })))
}

#[derive(Deserialize)]
pub struct CreatePayableReq {
    pub supplier_id: Uuid,
    pub source_type: String,
    pub amount: Decimal,
    pub remark: Option<String>,
}

pub async fn create_payable(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreatePayableReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.confirm_finance, "应付确认")?;
    if req.amount <= Decimal::ZERO {
        return Err(AppError::BadRequest("应付金额必须大于 0".into()));
    }
    let mut tx = state.db.begin().await?;
    let doc_no = docno::next_no(&mut tx, "AP").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payables (doc_no, supplier_id, source_type, amount, status, remark, created_by)
         VALUES ($1,$2,$3,$4,'OPEN',$5,$6) RETURNING id",
    )
    .bind(&doc_no)
    .bind(req.supplier_id)
    .bind(req.source_type.trim())
    .bind(req.amount)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "payable",
        Some(&id.to_string()),
        json!({ "doc_no": doc_no, "amount": req.amount.to_string() }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "doc_no": doc_no })))
}

// ============ 收付款 ============

#[derive(Deserialize)]
pub struct ReceiptPaymentQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    direction: Option<String>,
    party_type: Option<String>,
    party_id: Option<Uuid>,
}

pub async fn list_receipts_payments(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReceiptPaymentQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_finance,
            user.permissions.view_all_data,
            user.permissions.confirm_finance,
        ],
        "查看收付款",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: None,
    };

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM receipts_payments rp
         WHERE ($1::text IS NULL OR rp.direction = $1)
           AND ($2::text IS NULL OR rp.party_type = $2)
           AND ($3::uuid IS NULL OR rp.party_id = $3)",
    )
    .bind(&q.direction)
    .bind(&q.party_type)
    .bind(q.party_id)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', rp.id, 'pv_no', rp.pv_no, 'direction', rp.direction,
            'party_type', rp.party_type, 'party_id', rp.party_id,
            'party_name', CASE WHEN rp.party_type = 'CUSTOMER' THEN c.name ELSE s.name END,
            'amount', rp.amount::text,
            'allocated_amount', COALESCE((SELECT SUM(pa.amount) FROM payment_allocations pa
                                          WHERE pa.receipt_payment_id = rp.id), 0)::text,
            'remaining_amount', (rp.amount - COALESCE((SELECT SUM(pa.amount) FROM payment_allocations pa
                                                       WHERE pa.receipt_payment_id = rp.id), 0))::text,
            'status', CASE
                WHEN COALESCE((SELECT SUM(pa.amount) FROM payment_allocations pa
                               WHERE pa.receipt_payment_id = rp.id), 0) <= 0 THEN 'UNALLOCATED'
                WHEN COALESCE((SELECT SUM(pa.amount) FROM payment_allocations pa
                               WHERE pa.receipt_payment_id = rp.id), 0) >= rp.amount THEN 'SETTLED'
                ELSE 'PARTIAL'
            END,
            'method', rp.method, 'remark', rp.remark, 'created_at', rp.created_at
         ) AS data
         FROM receipts_payments rp
         LEFT JOIN customers c ON rp.party_type = 'CUSTOMER' AND c.id = rp.party_id
         LEFT JOIN suppliers s ON rp.party_type = 'SUPPLIER' AND s.id = rp.party_id
         WHERE ($1::text IS NULL OR rp.direction = $1)
           AND ($2::text IS NULL OR rp.party_type = $2)
           AND ($3::uuid IS NULL OR rp.party_id = $3)
         ORDER BY rp.created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(&q.direction)
    .bind(&q.party_type)
    .bind(q.party_id)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct CreateReceiptPaymentReq {
    pub direction: String,
    pub party_type: String,
    pub party_id: Uuid,
    pub amount: Decimal,
    pub method: Option<String>,
    pub remark: Option<String>,
}

pub async fn create_receipt_payment(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateReceiptPaymentReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_finance, "收付款管理")?;
    if req.direction != "RECEIPT" && req.direction != "PAYMENT" {
        return Err(AppError::BadRequest("收付款方向非法".into()));
    }
    if req.party_type != "CUSTOMER" && req.party_type != "SUPPLIER" {
        return Err(AppError::BadRequest("往来单位类型非法".into()));
    }
    if req.amount <= Decimal::ZERO {
        return Err(AppError::BadRequest("金额必须大于 0".into()));
    }

    let mut tx = state.db.begin().await?;
    let pv_no = docno::next_no(&mut tx, "PM").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO receipts_payments
         (pv_no, direction, party_type, party_id, amount, method, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(&pv_no)
    .bind(&req.direction)
    .bind(&req.party_type)
    .bind(req.party_id)
    .bind(req.amount)
    .bind(&req.method)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "receipt_payment",
        Some(&id.to_string()),
        json!({ "pv_no": pv_no, "direction": req.direction, "amount": req.amount.to_string() }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "pv_no": pv_no })))
}

#[derive(Deserialize)]
pub struct AllocationReq {
    pub target_type: String,
    pub target_id: Uuid,
    pub amount: Decimal,
}

#[derive(Deserialize)]
pub struct AllocateReq {
    #[serde(default)]
    pub allocations: Vec<AllocationReq>,
}

pub async fn allocate_receipt_payment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<AllocateReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_finance, "收付款核销")?;
    if req.allocations.is_empty() {
        return Err(AppError::BadRequest("请至少录入一条核销明细".into()));
    }

    let mut tx = state.db.begin().await?;
    let rp_amount: Decimal =
        sqlx::query_scalar("SELECT amount FROM receipts_payments WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("收付款单不存在".into()))?;

    let mut sum = Decimal::ZERO;
    for a in &req.allocations {
        if a.target_type != "RECEIVABLE" && a.target_type != "PAYABLE" {
            return Err(AppError::BadRequest("核销目标类型非法".into()));
        }
        if a.amount <= Decimal::ZERO {
            return Err(AppError::BadRequest("核销金额必须大于 0".into()));
        }
        sum += a.amount;
    }
    if sum > rp_amount {
        return Err(AppError::BadRequest("核销金额合计不能超过收付款金额".into()));
    }

    for a in &req.allocations {
        let (target_amount, target_settled) = if a.target_type == "RECEIVABLE" {
            sqlx::query_as::<_, (Decimal, Decimal)>(
                "SELECT amount, settled_amount FROM receivables WHERE id = $1 FOR UPDATE",
            )
            .bind(a.target_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("应收单不存在".into()))?
        } else {
            sqlx::query_as::<_, (Decimal, Decimal)>(
                "SELECT amount, settled_amount FROM payables WHERE id = $1 FOR UPDATE",
            )
            .bind(a.target_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("应付单不存在".into()))?
        };

        let new_settled = target_settled + a.amount;
        let new_status = if new_settled >= target_amount {
            "SETTLED"
        } else if new_settled > Decimal::ZERO {
            "PARTIAL"
        } else {
            "OPEN"
        };

        if a.target_type == "RECEIVABLE" {
            sqlx::query("UPDATE receivables SET settled_amount = $2, status = $3 WHERE id = $1")
                .bind(a.target_id)
                .bind(new_settled)
                .bind(new_status)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("UPDATE payables SET settled_amount = $2, status = $3 WHERE id = $1")
                .bind(a.target_id)
                .bind(new_settled)
                .bind(new_status)
                .execute(&mut *tx)
                .await?;
        }

        sqlx::query(
            "INSERT INTO payment_allocations (receipt_payment_id, target_type, target_id, amount)
             VALUES ($1,$2,$3,$4)",
        )
        .bind(id)
        .bind(&a.target_type)
        .bind(a.target_id)
        .bind(a.amount)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "ALLOCATE",
        "receipt_payment",
        Some(&id.to_string()),
        json!({ "total": sum.to_string() }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "allocated": sum.to_string() })))
}

// ============ 费用 ============

#[derive(Deserialize)]
pub struct ExpenseQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    category: Option<String>,
}

pub async fn list_expenses(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ExpenseQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_finance,
            user.permissions.view_all_data,
            user.permissions.confirm_finance,
        ],
        "查看费用",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM expenses
         WHERE ($1::text IS NULL OR expense_no ILIKE $1 OR category ILIKE $1)
           AND ($2::text IS NULL OR category = $2)",
    )
    .bind(&kw)
    .bind(&q.category)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', e.id, 'expense_no', e.expense_no, 'category', e.category,
            'amount', e.amount::text, 'occurred_at', e.occurred_at,
            'remark', e.remark, 'created_at', e.created_at
         ) AS data
         FROM expenses e
         WHERE ($1::text IS NULL OR e.expense_no ILIKE $1 OR e.category ILIKE $1)
           AND ($2::text IS NULL OR e.category = $2)
         ORDER BY e.created_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(&kw)
    .bind(&q.category)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct CreateExpenseReq {
    pub category: String,
    pub amount: Decimal,
    pub occurred_at: Option<DateTime<chrono::FixedOffset>>,
    pub remark: Option<String>,
}

pub async fn create_expense(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateExpenseReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_finance, "费用管理")?;
    if req.category.trim().is_empty() {
        return Err(AppError::BadRequest("费用类别不能为空".into()));
    }
    if req.amount <= Decimal::ZERO {
        return Err(AppError::BadRequest("费用金额必须大于 0".into()));
    }
    let occurred = req
        .occurred_at
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|| timeutil::now().with_timezone(&Utc));

    let mut tx = state.db.begin().await?;
    let expense_no = docno::next_no(&mut tx, "EXP").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO expenses (expense_no, category, amount, occurred_at, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(&expense_no)
    .bind(req.category.trim())
    .bind(req.amount)
    .bind(occurred)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "expense",
        Some(&id.to_string()),
        json!({ "expense_no": expense_no, "amount": req.amount.to_string() }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "expense_no": expense_no })))
}

pub async fn summary(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_finance,
            user.permissions.view_all_data,
            user.permissions.confirm_finance,
        ],
        "查看财务汇总",
    )?;

    let row = sqlx::query(
        "SELECT jsonb_build_object(
            'receivable_open', (SELECT COALESCE(SUM(amount - settled_amount), 0)::text
                                FROM receivables WHERE status <> 'SETTLED'),
            'payable_open', (SELECT COALESCE(SUM(amount - settled_amount), 0)::text
                             FROM payables WHERE status <> 'SETTLED'),
            'receipt_total', (SELECT COALESCE(SUM(amount), 0)::text
                              FROM receipts_payments WHERE direction = 'RECEIPT'),
            'payment_total', (SELECT COALESCE(SUM(amount), 0)::text
                              FROM receipts_payments WHERE direction = 'PAYMENT'),
            'expense_total', (SELECT COALESCE(SUM(amount), 0)::text FROM expenses)
         ) AS data",
    )
    .fetch_one(&state.db)
    .await?;
    Ok(Json(row.get::<Value, _>("data")))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/receivables", get(list_receivables).post(create_receivable))
        .route("/payables", get(list_payables).post(create_payable))
        .route(
            "/receipts-payments",
            get(list_receipts_payments).post(create_receipt_payment),
        )
        .route("/receipts-payments/:id/allocate", post(allocate_receipt_payment))
        .route("/expenses", get(list_expenses).post(create_expense))
        .route("/finance/summary", get(summary))
}
