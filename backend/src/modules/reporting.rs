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

const REPORT_SELECT: &str = "jsonb_build_object(
    'id', wr.id, 'report_no', wr.report_no,
    'production_order_id', wr.production_order_id, 'order_no', o.order_no, 'style_name', st.name,
    'process_id', wr.process_id, 'process_name', p.name,
    'employee_id', wr.employee_id, 'employee_name', e.name,
    'qty', wr.qty, 'qty_ok', wr.qty_ok, 'qty_rework', wr.qty_rework, 'qty_scrap', wr.qty_scrap,
    'rate_amount', wr.rate_amount::text, 'wage_state', wr.wage_state, 'status', wr.status,
    'occurred_at', wr.occurred_at, 'remark', wr.remark, 'version', wr.version, 'created_at', wr.created_at
)";

fn report_from() -> &'static str {
    "FROM work_reports wr
     JOIN production_orders o ON o.id = wr.production_order_id
     JOIN styles st ON st.id = o.style_id
     JOIN processes p ON p.id = wr.process_id
     JOIN employees e ON e.id = wr.employee_id"
}

/// 按报工发生时间匹配计件单价（优先员工专属，其次通用；取最近生效）
pub async fn match_rate(
    conn: &mut sqlx::PgConnection,
    process_id: Uuid,
    employee_id: Uuid,
    at: DateTime<Utc>,
) -> AppResult<Decimal> {
    let rate: Option<Decimal> = sqlx::query_scalar(
        "SELECT rate_amount FROM piece_rates
         WHERE process_id = $1 AND effective_from <= $3
           AND (employee_id = $2 OR employee_id IS NULL)
         ORDER BY (employee_id IS NOT NULL) DESC, effective_from DESC
         LIMIT 1",
    )
    .bind(process_id)
    .bind(employee_id)
    .bind(at)
    .fetch_optional(conn)
    .await?;
    Ok(rate.unwrap_or(Decimal::ZERO))
}

#[derive(Deserialize)]
pub struct SelfReportReq {
    pub code: String,
    pub process_id: Option<Uuid>,
    pub qty: i32,
    pub occurred_at: Option<DateTime<chrono::FixedOffset>>,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
}

pub async fn self_report(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<SelfReportReq>,
) -> AppResult<Json<Value>> {
    let employee_id = user
        .employee_id
        .ok_or_else(|| AppError::BadRequest("当前账号未绑定员工，无法报工".into()))?;
    if req.qty <= 0 {
        return Err(AppError::BadRequest("报工数量必须大于 0".into()));
    }

    let mut tx = state.db.begin().await?;

    // 幂等：同一提交人 + 幂等键，直接返回既有单据
    if let Some(key) = req.idempotency_key.as_deref() {
        if !key.trim().is_empty() {
            let existing = sqlx::query(&format!(
                "SELECT {} AS data {} WHERE wr.created_by = $1 AND wr.idempotency_key = $2",
                REPORT_SELECT,
                report_from()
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

    let code_row = sqlx::query_as::<_, (Uuid, Uuid, bool)>(
        "SELECT production_order_id, process_id, is_active FROM report_codes WHERE code = $1",
    )
    .bind(req.code.trim())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("报工码无效".into()))?;
    let (order_id, code_process, code_active) = code_row;
    if !code_active {
        return Err(AppError::Conflict("报工码已停用".into()));
    }
    let process_id = req.process_id.unwrap_or(code_process);

    let order_status: String = sqlx::query_scalar("SELECT status FROM production_orders WHERE id = $1")
        .bind(order_id)
        .fetch_one(&mut *tx)
        .await?;
    if order_status != "CONFIRMED" {
        return Err(AppError::Conflict("生产单未处于进行状态，无法报工".into()));
    }

    let occurred = req
        .occurred_at
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|| timeutil::now().with_timezone(&Utc));
    let rate = match_rate(&mut *tx, process_id, employee_id, occurred).await?;

    let report_no = docno::next_no(&mut tx, "WR").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO work_reports
         (report_no, production_order_id, process_id, employee_id, qty, rate_amount,
          occurred_at, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) RETURNING id",
    )
    .bind(&report_no)
    .bind(order_id)
    .bind(process_id)
    .bind(employee_id)
    .bind(req.qty)
    .bind(rate)
    .bind(occurred)
    .bind(&req.remark)
    .bind(req.idempotency_key.as_deref())
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    audit::record(&mut tx, Some(user.account_id), "SELF_REPORT", "work_report", Some(&id.to_string()), json!({ "report_no": report_no, "qty": req.qty })).await?;

    let row = sqlx::query(&format!("SELECT {} AS data {} WHERE wr.id = $1", REPORT_SELECT, report_from()))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let data = row.get::<Value, _>("data");
    tx.commit().await?;
    Ok(Json(data))
}

#[derive(Deserialize)]
pub struct ReportQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
    employee_id: Option<Uuid>,
    production_order_id: Option<Uuid>,
}

pub async fn list_reports(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReportQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.review_report,
            user.permissions.manage_production,
            user.permissions.view_all_data,
            user.permissions.view_self_report,
        ],
        "查看报工",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    // 仅工人（无审核/全局权限）只能看本人
    let own_only = !(user.permissions.review_report
        || user.permissions.manage_production
        || user.permissions.view_all_data);
    let scope_emp = if own_only {
        Some(user.employee_id.ok_or_else(|| AppError::Forbidden("未绑定员工".into()))?)
    } else {
        q.employee_id
    };
    // 组级数据范围：非全局用户仅可见所属组员工的报工（工人走本人过滤，不再叠加组过滤）
    let group_scope = if own_only { None } else { user.group_scope() };

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR wr.report_no ILIKE $1 OR o.order_no ILIKE $1)
            AND ($2::text IS NULL OR wr.status = $2)
            AND ($3::uuid IS NULL OR wr.employee_id = $3)
            AND ($4::uuid IS NULL OR wr.production_order_id = $4)
            AND ($5::uuid[] IS NULL OR e.group_id = ANY($5))",
        report_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(scope_emp)
    .bind(q.production_order_id)
    .bind(&group_scope)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR wr.report_no ILIKE $1 OR o.order_no ILIKE $1)
            AND ($2::text IS NULL OR wr.status = $2)
            AND ($3::uuid IS NULL OR wr.employee_id = $3)
            AND ($4::uuid IS NULL OR wr.production_order_id = $4)
            AND ($5::uuid[] IS NULL OR e.group_id = ANY($5))
         ORDER BY wr.created_at DESC LIMIT $6 OFFSET $7",
        REPORT_SELECT,
        report_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(scope_emp)
    .bind(q.production_order_id)
    .bind(&group_scope)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct ReviewReq {
    pub qty_ok: i32,
    pub qty_rework: i32,
    pub qty_scrap: i32,
    pub remark: Option<String>,
}

pub async fn review_report(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.review_report, "审核报工")?;
    if req.qty_ok < 0 || req.qty_rework < 0 || req.qty_scrap < 0 {
        return Err(AppError::BadRequest("审核数量不能为负".into()));
    }

    let mut tx = state.db.begin().await?;
    let row = sqlx::query_as::<_, (i32, String, Uuid, Uuid)>(
        "SELECT qty, status, production_order_id, process_id FROM work_reports WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("报工单不存在".into()))?;
    let (qty, status, order_id, process_id) = row;
    if status != "PENDING" {
        return Err(AppError::Conflict("该报工单已审核".into()));
    }
    if req.qty_ok + req.qty_rework + req.qty_scrap != qty {
        return Err(AppError::BadRequest(format!(
            "合格 + 返修 + 报废 必须等于报工数量 {qty}"
        )));
    }

    sqlx::query(
        "UPDATE work_reports SET qty_ok = $2, qty_rework = $3, qty_scrap = $4,
            status = 'REVIEWED', wage_state = 'REVIEWED', remark = COALESCE($5, remark),
            reviewed_by = $6, reviewed_at = now(), updated_at = now(), version = version + 1
         WHERE id = $1",
    )
    .bind(id)
    .bind(req.qty_ok)
    .bind(req.qty_rework)
    .bind(req.qty_scrap)
    .bind(&req.remark)
    .bind(user.account_id)
    .execute(&mut *tx)
    .await?;

    let mut rework_task_no: Option<String> = None;
    if req.qty_rework > 0 {
        let task_no = docno::next_no(&mut tx, "RW").await?;
        sqlx::query(
            "INSERT INTO rework_tasks (task_no, production_order_id, source_report_id, process_id, qty, created_by)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(&task_no)
        .bind(order_id)
        .bind(id)
        .bind(process_id)
        .bind(req.qty_rework)
        .bind(user.account_id)
        .execute(&mut *tx)
        .await?;
        rework_task_no = Some(task_no);
    }

    audit::record(&mut tx, Some(user.account_id), "REVIEW", "work_report", Some(&id.to_string()), json!({
        "qty_ok": req.qty_ok, "qty_rework": req.qty_rework, "qty_scrap": req.qty_scrap
    })).await?;

    let row = sqlx::query(&format!("SELECT {} AS data {} WHERE wr.id = $1", REPORT_SELECT, report_from()))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let data = row.get::<Value, _>("data");
    tx.commit().await?;
    Ok(Json(json!({ "report": data, "rework_task_no": rework_task_no })))
}

#[derive(Deserialize)]
pub struct RemakeReq {
    pub production_order_id: Uuid,
    pub process_id: Uuid,
    pub employee_id: Uuid,
    pub qty: i32,
    pub remark: Option<String>,
}

pub async fn remake(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<RemakeReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(
        user.permissions.review_report || user.permissions.manage_production,
        "补做登记",
    )?;
    if req.qty <= 0 {
        return Err(AppError::BadRequest("补做数量必须大于 0".into()));
    }
    let mut tx = state.db.begin().await?;
    let occurred = timeutil::now().with_timezone(&Utc);
    let rate = match_rate(&mut *tx, req.process_id, req.employee_id, occurred).await?;
    let report_no = docno::next_no(&mut tx, "WR").await?;
    let remark = format!("补做：{}", req.remark.unwrap_or_default());
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO work_reports
         (report_no, production_order_id, process_id, employee_id, qty, rate_amount,
          status, wage_state, occurred_at, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,'REVIEWED','REVIEWED',$7,$8,$9) RETURNING id",
    )
    .bind(&report_no)
    .bind(req.production_order_id)
    .bind(req.process_id)
    .bind(req.employee_id)
    .bind(req.qty)
    .bind(rate)
    .bind(occurred)
    .bind(&remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    // 补做视作直接合格
    sqlx::query("UPDATE work_reports SET qty_ok = qty WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(&mut tx, Some(user.account_id), "REMAKE", "work_report", Some(&id.to_string()), json!({ "qty": req.qty })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "report_no": report_no })))
}

const REWORK_SELECT: &str = "jsonb_build_object(
    'id', rt.id, 'task_no', rt.task_no, 'production_order_id', rt.production_order_id,
    'order_no', o.order_no, 'style_name', st.name, 'process_id', rt.process_id, 'process_name', p.name,
    'qty', rt.qty, 'ok_qty', rt.ok_qty, 'scrap_qty', rt.scrap_qty, 'status', rt.status,
    'version', rt.version, 'remark', rt.remark, 'created_at', rt.created_at, 'completed_at', rt.completed_at
)";

fn rework_from() -> &'static str {
    "FROM rework_tasks rt
     JOIN production_orders o ON o.id = rt.production_order_id
     JOIN styles st ON st.id = o.style_id
     JOIN processes p ON p.id = rt.process_id"
}

#[derive(Deserialize)]
pub struct ReworkQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    status: Option<String>,
    keyword: Option<String>,
}

pub async fn list_rework(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReworkQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.review_report,
            user.permissions.manage_production,
            user.permissions.view_all_data,
        ],
        "查看返工任务",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();
    // 组级数据范围：按生产单所属组过滤返工任务
    let group_scope = user.group_scope();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR rt.task_no ILIKE $1 OR o.order_no ILIKE $1)
            AND ($2::text IS NULL OR rt.status = $2)
            AND ($3::uuid[] IS NULL OR EXISTS (
                SELECT 1 FROM production_order_groups pog
                WHERE pog.production_order_id = rt.production_order_id AND pog.group_id = ANY($3)))",
        rework_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(&group_scope)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR rt.task_no ILIKE $1 OR o.order_no ILIKE $1)
            AND ($2::text IS NULL OR rt.status = $2)
            AND ($3::uuid[] IS NULL OR EXISTS (
                SELECT 1 FROM production_order_groups pog
                WHERE pog.production_order_id = rt.production_order_id AND pog.group_id = ANY($3)))
         ORDER BY rt.created_at DESC LIMIT $4 OFFSET $5",
        REWORK_SELECT,
        rework_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(&group_scope)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct ReworkCompleteReq {
    pub ok_qty: i32,
    pub scrap_qty: i32,
    pub version: i32,
}

pub async fn complete_rework(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReworkCompleteReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.review_report, "返工完成登记")?;
    if req.ok_qty < 0 || req.scrap_qty < 0 {
        return Err(AppError::BadRequest("数量不能为负".into()));
    }

    let mut tx = state.db.begin().await?;
    let row = sqlx::query_as::<_, (i32, String, i32, Uuid, Uuid)>(
        "SELECT qty, status, version, production_order_id, process_id FROM rework_tasks WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("返工任务不存在".into()))?;
    let (qty, status, version, order_id, process_id) = row;
    if status != "PENDING" {
        return Err(AppError::Conflict("该返工任务已完成".into()));
    }
    if version != req.version {
        return Err(AppError::Conflict("数据已被他人修改，请刷新后重试".into()));
    }
    if req.ok_qty + req.scrap_qty != qty {
        return Err(AppError::BadRequest(format!("合格 + 报废 必须等于返工数量 {qty}")));
    }

    sqlx::query(
        "UPDATE rework_tasks SET ok_qty = $2, scrap_qty = $3, status = 'DONE',
            completed_at = now(), version = version + 1 WHERE id = $1",
    )
    .bind(id)
    .bind(req.ok_qty)
    .bind(req.scrap_qty)
    .execute(&mut *tx)
    .await?;

    // 返工合格数量计入计件工资
    if req.ok_qty > 0 {
        let occurred = timeutil::now().with_timezone(&Utc);
        let report_no = docno::next_no(&mut tx, "WR").await?;
        // 取原报工的员工
        let employee_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT employee_id FROM work_reports WHERE production_order_id = $1 AND process_id = $2
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind(order_id)
        .bind(process_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(emp) = employee_id {
            let rate = match_rate(&mut *tx, process_id, emp, occurred).await?;
            sqlx::query(
                "INSERT INTO work_reports
                 (report_no, production_order_id, process_id, employee_id, qty, qty_ok, rate_amount,
                  status, wage_state, occurred_at, remark, created_by)
                 VALUES ($1,$2,$3,$4,$5,$5,$6,'REVIEWED','REVIEWED',$7,'返工合格',$8)",
            )
            .bind(&report_no)
            .bind(order_id)
            .bind(process_id)
            .bind(emp)
            .bind(req.ok_qty)
            .bind(rate)
            .bind(occurred)
            .bind(user.account_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    audit::record(&mut tx, Some(user.account_id), "REWORK_DONE", "rework_task", Some(&id.to_string()), json!({ "ok_qty": req.ok_qty, "scrap_qty": req.scrap_qty })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/work-reports/self", post(self_report))
        .route("/work-reports", get(list_reports))
        .route("/work-reports/remake", post(remake))
        .route("/work-reports/:id/review", post(review_report))
        .route("/rework-tasks", get(list_rework))
        .route("/rework-tasks/:id/complete", post(complete_rework))
}
