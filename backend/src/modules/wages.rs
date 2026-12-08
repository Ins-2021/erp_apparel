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

#[derive(Deserialize)]
pub struct RateQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    process_id: Option<Uuid>,
    employee_id: Option<Uuid>,
}

pub async fn list_rates(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<RateQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_piece_rate,
            user.permissions.manage_wage_settlement,
            user.permissions.view_all_data,
        ],
        "查看计件单价",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM piece_rates pr JOIN processes p ON p.id = pr.process_id
         LEFT JOIN employees e ON e.id = pr.employee_id
         WHERE ($1::text IS NULL OR p.name ILIKE $1 OR p.code ILIKE $1)
           AND ($2::uuid IS NULL OR pr.process_id = $2)
           AND ($3::uuid IS NULL OR pr.employee_id = $3)",
    )
    .bind(&kw)
    .bind(q.process_id)
    .bind(q.employee_id)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', pr.id, 'process_id', pr.process_id, 'process_name', p.name, 'process_code', p.code,
            'employee_id', pr.employee_id, 'employee_name', e.name,
            'rate_amount', pr.rate_amount::text, 'effective_from', pr.effective_from, 'created_at', pr.created_at
         ) AS data
         FROM piece_rates pr
         JOIN processes p ON p.id = pr.process_id
         LEFT JOIN employees e ON e.id = pr.employee_id
         WHERE ($1::text IS NULL OR p.name ILIKE $1 OR p.code ILIKE $1)
           AND ($2::uuid IS NULL OR pr.process_id = $2)
           AND ($3::uuid IS NULL OR pr.employee_id = $3)
         ORDER BY pr.created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(&kw)
    .bind(q.process_id)
    .bind(q.employee_id)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;
    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct CreateRateReq {
    pub process_id: Uuid,
    pub employee_id: Option<Uuid>,
    pub rate_amount: Decimal,
    pub effective_from: Option<DateTime<chrono::FixedOffset>>,
}

pub async fn create_rate(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateRateReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_piece_rate, "计件单价管理")?;
    if req.rate_amount < Decimal::ZERO {
        return Err(AppError::BadRequest("单价不能为负".into()));
    }
    let effective = req
        .effective_from
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|| timeutil::now().with_timezone(&Utc));

    let mut tx = state.db.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO piece_rates (process_id, employee_id, rate_amount, effective_from, created_by)
         VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(req.process_id)
    .bind(req.employee_id)
    .bind(req.rate_amount)
    .bind(effective)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(user.account_id), "CREATE", "piece_rate", Some(&id.to_string()), json!({ "rate_amount": req.rate_amount.to_string() })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
pub struct SettlementQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    status: Option<String>,
}

pub async fn list_settlements(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<SettlementQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_wage_settlement,
            user.permissions.view_all_data,
        ],
        "查看工资结算",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: None,
    };

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM wage_settlements WHERE ($1::text IS NULL OR status = $1)",
    )
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', ws.id, 'settlement_no', ws.settlement_no, 'month', ws.month, 'status', ws.status,
            'total_amount', ws.total_amount::text, 'item_count', ws.item_count,
            'generated_at', ws.generated_at, 'locked_at', ws.locked_at, 'version', ws.version
         ) AS data
         FROM wage_settlements ws
         WHERE ($1::text IS NULL OR ws.status = $1)
         ORDER BY ws.month DESC LIMIT $2 OFFSET $3",
    )
    .bind(&q.status)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;
    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

const SETTLEMENT_SELECT: &str = "jsonb_build_object(
    'id', ws.id, 'settlement_no', ws.settlement_no, 'month', ws.month, 'status', ws.status,
    'total_amount', ws.total_amount::text, 'item_count', ws.item_count,
    'generated_at', ws.generated_at, 'locked_at', ws.locked_at, 'version', ws.version
)";

pub async fn get_settlement(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_wage_settlement,
            user.permissions.view_all_data,
        ],
        "查看工资结算",
    )?;
    let row = sqlx::query(&format!(
        "SELECT ({}) || jsonb_build_object(
            'items', COALESCE((SELECT jsonb_agg(jsonb_build_object(
                'id', i.id, 'employee_id', i.employee_id, 'employee_name', e.name,
                'process_id', i.process_id, 'process_name', p.name,
                'ok_qty', i.ok_qty, 'rate_amount', i.rate_amount::text, 'amount', i.amount::text)
                ORDER BY e.name) FROM wage_settlement_items i
                JOIN employees e ON e.id = i.employee_id
                JOIN processes p ON p.id = i.process_id WHERE i.settlement_id = ws.id), '[]'::jsonb),
            'supplements', COALESCE((SELECT jsonb_agg(jsonb_build_object(
                'id', s.id, 'employee_id', s.employee_id, 'employee_name', e.name,
                'amount', s.amount::text, 'reason', s.reason, 'created_at', s.created_at)
                ORDER BY s.created_at) FROM wage_supplements s
                JOIN employees e ON e.id = s.employee_id WHERE s.settlement_id = ws.id), '[]'::jsonb)
         ) AS data
         FROM wage_settlements ws WHERE ws.id = $1",
        SETTLEMENT_SELECT
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("结算单不存在".into()))?;
    Ok(Json(row.get::<Value, _>("data")))
}

#[derive(Deserialize)]
pub struct GenerateSettlementReq {
    pub month: String,
}

pub async fn generate_settlement(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<GenerateSettlementReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_wage_settlement, "工资结算")?;
    let (start, end) = timeutil::month_range(&req.month)?;
    let start = start.with_timezone(&Utc);
    let end = end.with_timezone(&Utc);

    let mut tx = state.db.begin().await?;
    let existing: i64 = sqlx::query_scalar("SELECT count(*) FROM wage_settlements WHERE month = $1")
        .bind(&req.month)
        .fetch_one(&mut *tx)
        .await?;
    if existing > 0 {
        return Err(AppError::Conflict(format!("{} 的结算单已存在", req.month)));
    }

    let rows = sqlx::query_as::<_, (Uuid, Uuid, Decimal, i32, Decimal)>(
        "SELECT employee_id, process_id, rate_amount, SUM(qty_ok)::int AS ok_qty,
                SUM(qty_ok * rate_amount) AS amount
         FROM work_reports
         WHERE status = 'REVIEWED' AND wage_state = 'REVIEWED'
           AND occurred_at >= $1 AND occurred_at < $2
         GROUP BY employee_id, process_id, rate_amount",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;

    if rows.is_empty() {
        return Err(AppError::BadRequest(format!("{} 无可结算的报工记录", req.month)));
    }

    let mut total = Decimal::ZERO;
    let mut items: Vec<(Uuid, Uuid, i32, Decimal, Decimal)> = Vec::with_capacity(rows.len());
    for (employee_id, process_id, rate_amount, ok_qty, amount) in &rows {
        total += *amount;
        items.push((*employee_id, *process_id, *ok_qty, *rate_amount, *amount));
    }

    let settlement_no = docno::next_no(&mut tx, "WS").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO wage_settlements
         (settlement_no, month, status, total_amount, item_count, generated_by, generated_at)
         VALUES ($1,$2,'PENDING_REVIEW',$3,$4,$5, now()) RETURNING id",
    )
    .bind(&settlement_no)
    .bind(&req.month)
    .bind(total)
    .bind(items.len() as i32)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for (employee_id, process_id, ok_qty, rate_amount, amount) in &items {
        sqlx::query(
            "INSERT INTO wage_settlement_items
             (settlement_id, employee_id, process_id, ok_qty, rate_amount, amount)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(employee_id)
        .bind(process_id)
        .bind(ok_qty)
        .bind(rate_amount)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE work_reports SET wage_state = 'SETTLED'
         WHERE status = 'REVIEWED' AND wage_state = 'REVIEWED'
           AND occurred_at >= $1 AND occurred_at < $2",
    )
    .bind(start)
    .bind(end)
    .execute(&mut *tx)
    .await?;

    audit::record(&mut tx, Some(user.account_id), "GENERATE", "wage_settlement", Some(&id.to_string()), json!({ "month": req.month, "total": total.to_string() })).await?;
    tx.commit().await?;

    Ok(Json(json!({ "id": id, "settlement_no": settlement_no, "total_amount": total.to_string(), "item_count": items.len() })))
}

pub async fn lock_settlement(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_wage_settlement, "工资结算")?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE wage_settlements SET status = 'LOCKED', locked_at = now(), version = version + 1
         WHERE id = $1 AND status = 'PENDING_REVIEW'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("结算单不存在或已锁定".into()));
    }
    audit::record(&mut tx, Some(user.account_id), "LOCK", "wage_settlement", Some(&id.to_string()), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct SupplementReq {
    pub employee_id: Uuid,
    pub amount: Decimal,
    pub reason: String,
}

pub async fn add_supplement(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<SupplementReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_wage_settlement, "工资结算")?;
    if req.reason.trim().is_empty() {
        return Err(AppError::BadRequest("补差原因不能为空".into()));
    }

    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM wage_settlements WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("结算单不存在".into()))?;
    if status != "LOCKED" {
        return Err(AppError::Conflict("仅已锁定的结算单可补差".into()));
    }

    sqlx::query(
        "INSERT INTO wage_supplements (settlement_id, employee_id, amount, reason, created_by)
         VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(id)
    .bind(req.employee_id)
    .bind(req.amount)
    .bind(req.reason.trim())
    .bind(user.account_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE wage_settlements SET total_amount = total_amount + $2, version = version + 1 WHERE id = $1")
        .bind(id)
        .bind(req.amount)
        .execute(&mut *tx)
        .await?;

    audit::record(&mut tx, Some(user.account_id), "SUPPLEMENT", "wage_settlement", Some(&id.to_string()), json!({ "amount": req.amount.to_string(), "reason": req.reason })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/piece-rates", get(list_rates).post(create_rate))
        .route("/wage-settlements", get(list_settlements))
        .route("/wage-settlements/generate", post(generate_settlement))
        .route("/wage-settlements/:id", get(get_settlement))
        .route("/wage-settlements/:id/lock", post(lock_settlement))
        .route("/wage-settlements/:id/supplements", post(add_supplement))
}
