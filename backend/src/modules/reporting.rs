use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{forbidden, not_found, unprocessable, AppResult};
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{gen_no, now_beijing};
use crate::audit;

// ---------------------------------------------------------------------------
// 模型
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct WorkReportRow {
    pub id: Uuid,
    pub report_no: String,
    pub production_order_id: Uuid,
    pub production_order_spec_id: Uuid,
    pub process_id: Option<Uuid>,
    pub process_name_snapshot: String,
    pub employee_id: Uuid,
    pub employee_no_snapshot: String,
    pub employee_name_snapshot: String,
    pub group_id_snapshot: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub qty: i32,
    pub remark: String,
    pub source: String,
    pub status: String,
    pub review_qty_ok: Option<i32>,
    pub review_qty_rework: Option<i32>,
    pub review_qty_scrap: Option<i32>,
    #[serde(with = "rust_decimal::serde::str_option")]
    pub rate_amount: Option<Decimal>,
    pub wage_state: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const REPORT_COLS: &str = "id, report_no, production_order_id, production_order_spec_id, process_id, \
     process_name_snapshot, employee_id, employee_no_snapshot, employee_name_snapshot, group_id_snapshot, \
     occurred_at, qty, remark, source, status, review_qty_ok, review_qty_rework, review_qty_scrap, \
     rate_amount, wage_state, version, created_at";

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ReworkTaskRow {
    pub id: Uuid,
    pub task_no: String,
    pub source_report_id: Uuid,
    pub production_order_id: Uuid,
    pub production_order_spec_id: Uuid,
    pub process_id: Option<Uuid>,
    pub qty: i32,
    pub status: String,
    pub ok_qty: Option<i32>,
    pub scrap_qty: Option<i32>,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const REWORK_COLS: &str = "id, task_no, source_report_id, production_order_id, production_order_spec_id, \
     process_id, qty, status, ok_qty, scrap_qty, version, created_at";

// ---------------------------------------------------------------------------
// 请求模型
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SelfReportReq {
    pub code: String,
    pub process_id: Uuid,
    pub qty: i32,
    pub occurred_at: Option<DateTime<Utc>>,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LeaderReportItem {
    pub employee_id: Uuid,
    pub spec_id: Uuid,
    pub process_id: Uuid,
    pub qty: i32,
    pub occurred_at: Option<DateTime<Utc>>,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LeaderReportReq {
    pub items: Vec<LeaderReportItem>,
}

#[derive(Debug, Deserialize)]
pub struct ReviewReq {
    pub qty_ok: i32,
    pub qty_rework: i32,
    pub qty_scrap: i32,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetPriceReq {
    #[serde(with = "rust_decimal::serde::str")]
    pub rate_amount: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct ReworkCompleteReq {
    pub ok_qty: i32,
    pub scrap_qty: i32,
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct RemakeReq {
    pub qty: i32,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListReportsQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub employee_id: Option<Uuid>,
    pub production_order_id: Option<Uuid>,
    pub wage_state: Option<String>,
}

// ---------------------------------------------------------------------------
// 取价：按报工发生时间匹配当时有效单价（保存后固定）
// ---------------------------------------------------------------------------

async fn match_rate(
    conn: &mut sqlx::PgConnection,
    style_id: Uuid,
    process_id: Uuid,
    occurred_at: DateTime<Utc>,
) -> AppResult<Option<(Uuid, Decimal)>> {
    let row = sqlx::query_as::<_, (Uuid, Decimal)>(
        "SELECT id, amount FROM piece_rates
         WHERE style_id=$1 AND process_id=$2 AND effective_from <= $3
         ORDER BY effective_from DESC, created_at DESC LIMIT 1",
    )
    .bind(style_id).bind(process_id).bind(occurred_at)
    .fetch_optional(conn).await?;
    Ok(row)
}

// ---------------------------------------------------------------------------
// 报工创建（内部）
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
async fn create_report(
    tx: &mut sqlx::PgConnection,
    actor: &AuthUser,
    source: &str,
    production_order_id: Uuid,
    spec_id: Uuid,
    employee_id: Uuid,
    process_id: Uuid,
    qty: i32,
    occurred_at: DateTime<Utc>,
    remark: &str,
    idempotency_key: Option<&str>,
) -> AppResult<Uuid> {
    if qty <= 0 {
        return Err(unprocessable("报工数量必须为正整数"));
    }

    // 幂等：相同标识直接返回既有报工
    if let Some(key) = idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM work_reports WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            return Ok(id);
        }
    }

    let order = sqlx::query_as::<_, (String, Uuid, String)>(
        "SELECT status, style_id, style_no_snapshot FROM production_orders WHERE id=$1",
    )
    .bind(production_order_id)
    .fetch_optional(&mut *tx).await?
    .ok_or_else(|| not_found("生产单不存在"))?;
    if !matches!(order.0.as_str(), "DRAFT" | "CONFIRMED") {
        return Err(unprocessable("生产单已关闭或取消，不能报工"));
    }
    let style_id = order.1;

    let emp = sqlx::query_as::<_, (String, String, Option<Uuid>, bool)>(
        "SELECT employee_no, name, group_id, is_active FROM employees WHERE id=$1",
    )
    .bind(employee_id)
    .fetch_optional(&mut *tx).await?
    .ok_or_else(|| not_found("员工不存在"))?;
    if !emp.3 {
        return Err(unprocessable("员工已停用，不能报工"));
    }

    let process_name: String = sqlx::query_scalar("SELECT name FROM processes WHERE id=$1")
        .bind(process_id)
        .fetch_optional(&mut *tx).await?
        .ok_or_else(|| not_found("工序不存在"))?;

    let (rate_id, rate_amount, wage_state) = match match_rate(&mut *tx, style_id, process_id, occurred_at).await? {
        Some((rid, amount)) => (Some(rid), Some(amount), "PRICED"),
        None => (None, None, "PENDING_PRICE"),
    };

    let id = Uuid::new_v4();
    let report_no = gen_no("WR");
    sqlx::query(
        "INSERT INTO work_reports
         (id, report_no, production_order_id, production_order_spec_id, process_id, process_name_snapshot,
          employee_id, employee_no_snapshot, employee_name_snapshot, group_id_snapshot, occurred_at, qty,
          remark, source, rate_id, rate_amount, wage_state, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19)",
    )
    .bind(id).bind(&report_no).bind(production_order_id).bind(spec_id).bind(process_id).bind(&process_name)
    .bind(employee_id).bind(&emp.0).bind(&emp.1).bind(emp.2).bind(occurred_at).bind(qty)
    .bind(remark).bind(source).bind(rate_id).bind(rate_amount).bind(wage_state)
    .bind(idempotency_key).bind(actor.account_id())
    .execute(&mut *tx).await?;

    audit::record(
        tx, Some(actor.account_id()), actor.display_name(), "CREATE_WORK_REPORT",
        "work_reports", Some(id.to_string()), None,
        Some(serde_json::json!({
            "report_no": report_no, "qty": qty, "qty_source": source,
            "employee_id": employee_id, "spec_id": spec_id, "wage_state": wage_state
        })), None,
    ).await?;

    Ok(id)
}

/// 校验员工可在该生产单报工：显式分配优先，其次组别分配，最后无分配则放行。
async fn check_order_assignment(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
    employee_id: Uuid,
    employee_group: Option<Uuid>,
) -> AppResult<()> {
    let explicit: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM production_order_assignments WHERE production_order_id=$1 AND employee_id=$2)",
    ).bind(order_id).bind(employee_id).fetch_one(&mut *conn).await?;
    if explicit {
        return Ok(());
    }
    let group_assigned: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM production_order_assignments WHERE production_order_id=$1 AND group_id IS NOT NULL)",
    ).bind(order_id).fetch_one(&mut *conn).await?;
    if !group_assigned {
        return Ok(());
    }
    let group = employee_group.ok_or_else(|| unprocessable("该员工未分配组别，不能在该生产单报工"))?;
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM production_order_assignments WHERE production_order_id=$1 AND group_id=$2)",
    ).bind(order_id).bind(group).fetch_one(&mut *conn).await?;
    if ok {
        Ok(())
    } else {
        Err(forbidden("该员工组别未分配到此生产单，不能报工"))
    }
}

// ---------------------------------------------------------------------------
// 工人本人扫码报工
// ---------------------------------------------------------------------------

pub async fn self_report(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<SelfReportReq>,
) -> AppResult<Json<WorkReportRow>> {
    if !user.permissions.report_self {
        return Err(forbidden("无权报工"));
    }
    let code = req.code.trim();
    if code.is_empty() {
        return Err(unprocessable("报工码不能为空"));
    }
    let mut tx = state.db.begin().await?;

    let rc = sqlx::query_as::<_, (Uuid, Uuid, bool)>(
        "SELECT production_order_id, production_order_spec_id, is_active FROM report_codes WHERE code=$1",
    ).bind(code).fetch_optional(&mut *tx).await?
     .ok_or_else(|| not_found("报工码无效"))?;
    if !rc.2 {
        return Err(unprocessable("报工码已失效"));
    }

    // 工人身份来自登录会话，只能以本人身份报工
    let emp = sqlx::query_as::<_, (Uuid, Option<Uuid>, bool)>(
        "SELECT id, group_id, is_active FROM employees WHERE account_id=$1",
    ).bind(user.account_id()).fetch_optional(&mut *tx).await?
     .ok_or_else(|| forbidden("当前账号未绑定员工，无法报工"))?;
    if !emp.2 {
        return Err(unprocessable("员工已停用，不能报工"));
    }

    check_order_assignment(&mut tx, rc.0, emp.0, emp.1).await?;

    let occurred_at = req.occurred_at.unwrap_or_else(|| now_beijing().with_timezone(&Utc));
    let id = create_report(
        &mut tx, &user, "SCAN", rc.0, rc.1, emp.0, req.process_id, req.qty,
        occurred_at, req.remark.as_deref().unwrap_or(""), req.idempotency_key.as_deref(),
    ).await?;
    tx.commit().await?;

    let sql = format!("SELECT {REPORT_COLS} FROM work_reports WHERE id=$1");
    let row = sqlx::query_as::<_, WorkReportRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 组长代录 / 批量录入
// ---------------------------------------------------------------------------

pub async fn leader_report(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<LeaderReportReq>,
) -> AppResult<Json<Vec<WorkReportRow>>> {
    if !user.permissions.report_leader {
        return Err(forbidden("无权代录报工"));
    }
    // 组长仅可代录授权组内员工
    let authorized: Option<Vec<Uuid>> = if user.permissions.production_read_all {
        None
    } else {
        Some(user.groups().to_vec())
    };

    let mut ids = Vec::new();
    let mut tx = state.db.begin().await?;
    for item in &req.items {
        let emp = sqlx::query_as::<_, (Option<Uuid>, bool)>(
            "SELECT group_id, is_active FROM employees WHERE id=$1",
        ).bind(item.employee_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("员工不存在"))?;
        if !emp.1 {
            return Err(unprocessable("员工已停用，不能报工"));
        }
        if let Some(groups) = &authorized {
            let g = emp.0.ok_or_else(|| forbidden("该员工未分配组别，不能代录"))?;
            if !groups.contains(&g) {
                return Err(forbidden("只能为授权组内员工代录报工"));
            }
        }
        let order_id: Uuid = sqlx::query_scalar(
            "SELECT production_order_id FROM production_order_specs WHERE id=$1",
        ).bind(item.spec_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("生产单规格不存在"))?;

        check_order_assignment(&mut tx, order_id, item.employee_id, emp.0).await?;

        let occurred_at = item.occurred_at.unwrap_or_else(|| now_beijing().with_timezone(&Utc));
        let id = create_report(
            &mut tx, &user, "LEADER", order_id, item.spec_id, item.employee_id, item.process_id,
            item.qty, occurred_at, item.remark.as_deref().unwrap_or(""), item.idempotency_key.as_deref(),
        ).await?;
        ids.push(id);
    }
    tx.commit().await?;

    let mut rows = Vec::with_capacity(ids.len());
    let sql = format!("SELECT {REPORT_COLS} FROM work_reports WHERE id=$1");
    for id in ids {
        rows.push(sqlx::query_as::<_, WorkReportRow>(&sql).bind(id).fetch_one(&state.db).await?);
    }
    Ok(Json(rows))
}

// ---------------------------------------------------------------------------
// 报工列表（数据范围）
// ---------------------------------------------------------------------------

pub async fn list_reports(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListReportsQuery>,
) -> AppResult<Json<Page<WorkReportRow>>> {
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;

    // 数据范围：
    //  - 全厂权限：全部
    //  - 组长：本组员工（group_id_snapshot 属于授权组）
    //  - 工人：仅本人
    let (scope_employee, scope_groups): (Option<Uuid>, Option<Vec<Uuid>>) =
        if user.permissions.production_read_all {
            (None, None)
        } else if user.permissions.production_read_group {
            (None, Some(user.groups().to_vec()))
        } else {
            let emp: Option<Uuid> = sqlx::query_scalar("SELECT id FROM employees WHERE account_id=$1")
                .bind(user.account_id()).fetch_optional(&state.db).await?;
            (Some(emp.unwrap_or(Uuid::nil())), None)
        };

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM work_reports wr
         WHERE ($1::text IS NULL OR wr.status=$1)
           AND ($2::uuid IS NULL OR wr.employee_id=$2)
           AND ($3::uuid IS NULL OR wr.production_order_id=$3)
           AND ($4::text IS NULL OR wr.wage_state=$4)
           AND ($5::uuid IS NULL OR wr.employee_id=$5)
           AND ($6::uuid[] IS NULL OR wr.group_id_snapshot = ANY($6))",
    )
    .bind(q.status.as_deref()).bind(q.employee_id).bind(q.production_order_id).bind(q.wage_state.as_deref())
    .bind(scope_employee).bind(scope_groups.clone())
    .fetch_one(&state.db).await?;

    let sql = format!(
        "SELECT {REPORT_COLS} FROM work_reports wr
         WHERE ($1::text IS NULL OR wr.status=$1)
           AND ($2::uuid IS NULL OR wr.employee_id=$2)
           AND ($3::uuid IS NULL OR wr.production_order_id=$3)
           AND ($4::text IS NULL OR wr.wage_state=$4)
           AND ($5::uuid IS NULL OR wr.employee_id=$5)
           AND ($6::uuid[] IS NULL OR wr.group_id_snapshot = ANY($6))
         ORDER BY wr.occurred_at DESC, wr.id LIMIT $7 OFFSET $8"
    );
    let items = sqlx::query_as::<_, WorkReportRow>(&sql)
        .bind(q.status.as_deref()).bind(q.employee_id).bind(q.production_order_id).bind(q.wage_state.as_deref())
        .bind(scope_employee).bind(scope_groups)
        .bind(page_size).bind(offset).fetch_all(&state.db).await?;

    Ok(Json(Page::new(items, total, page, page_size)))
}

// ---------------------------------------------------------------------------
// 审核：拆分合格 / 返修 / 报废
// ---------------------------------------------------------------------------

pub async fn review_report(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<ReviewReq>,
) -> AppResult<Json<WorkReportRow>> {
    if !user.permissions.report_review {
        return Err(forbidden("无权限审核报工"));
    }
    if req.qty_ok < 0 || req.qty_rework < 0 || req.qty_scrap < 0 {
        return Err(unprocessable("合格、返修、报废数量均不能为负"));
    }
    let mut tx = state.db.begin().await?;

    let report = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Option<Uuid>, i32, String)>(
        "SELECT production_order_id, production_order_spec_id, employee_id, process_id, qty, status
         FROM work_reports WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?
     .ok_or_else(|| not_found("报工不存在"))?;

    if report.5 != "PENDING" {
        return Err(unprocessable("该报工已审核，不能重复审核"));
    }
    if req.qty_ok + req.qty_rework + req.qty_scrap != report.4 {
        return Err(unprocessable("合格、返修、报废之和必须等于报工数量"));
    }

    sqlx::query(
        "UPDATE work_reports SET status='REVIEWED', review_qty_ok=$1, review_qty_rework=$2, review_qty_scrap=$3,
         reviewed_by=$4, reviewed_at=now(), version=version+1, updated_at=now() WHERE id=$5",
    )
    .bind(req.qty_ok).bind(req.qty_rework).bind(req.qty_scrap).bind(user.account_id()).bind(id)
    .execute(&mut *tx).await?;

    // 审核产生返修数量时，在同一事务内建立返工任务
    if req.qty_rework > 0 {
        let task_no = gen_no("RW");
        sqlx::query(
            "INSERT INTO rework_tasks
             (task_no, source_report_id, production_order_id, production_order_spec_id, process_id, qty, created_by)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        ).bind(&task_no).bind(id).bind(report.0).bind(report.1).bind(report.3).bind(req.qty_rework)
         .bind(user.account_id()).execute(&mut *tx).await?;
    }

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "REVIEW_WORK_REPORT",
        "work_reports", Some(id.to_string()), None,
        Some(serde_json::json!({
            "qty_ok": req.qty_ok, "qty_rework": req.qty_rework, "qty_scrap": req.qty_scrap,
            "remark": req.remark
        })), None,
    ).await?;
    tx.commit().await?;

    let sql = format!("SELECT {REPORT_COLS} FROM work_reports WHERE id=$1");
    let row = sqlx::query_as::<_, WorkReportRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

/// 工资授权人员为缺少价格的报工人工确认单价（不覆盖已有价格）。
pub async fn set_report_price(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<SetPriceReq>,
) -> AppResult<Json<WorkReportRow>> {
    if !user.permissions.wage_manage {
        return Err(forbidden("无权限确认单价"));
    }
    if req.rate_amount < Decimal::ZERO {
        return Err(unprocessable("单价不能为负"));
    }
    let mut tx = state.db.begin().await?;
    let state_now: Option<(String, Option<Decimal>)> =
        sqlx::query_as("SELECT wage_state, rate_amount FROM work_reports WHERE id=$1 FOR UPDATE")
            .bind(id).fetch_optional(&mut *tx).await?;
    let (wage_state, existing) = state_now.ok_or_else(|| not_found("报工不存在"))?;
    if existing.is_some() {
        return Err(unprocessable("该报工已有价格，不能通过此流程覆盖"));
    }
    if wage_state != "PENDING_PRICE" {
        return Err(unprocessable("该报工不需要补充价格"));
    }
    sqlx::query(
        "UPDATE work_reports SET rate_amount=$1, wage_state='PRICED', version=version+1, updated_at=now() WHERE id=$2",
    ).bind(req.rate_amount).bind(id).execute(&mut *tx).await?;
    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "SET_REPORT_PRICE",
        "work_reports", Some(id.to_string()), None,
        Some(serde_json::json!({"rate_amount": req.rate_amount})), None,
    ).await?;
    tx.commit().await?;

    let sql = format!("SELECT {REPORT_COLS} FROM work_reports WHERE id=$1");
    let row = sqlx::query_as::<_, WorkReportRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 返工
// ---------------------------------------------------------------------------

pub async fn list_rework(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListReportsQuery>,
) -> AppResult<Json<Page<ReworkTaskRow>>> {
    if !(user.permissions.rework_write || user.permissions.production_read_all || user.permissions.production_read_group) {
        return Err(forbidden("无权查看返工任务"));
    }
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let scope_groups: Option<Vec<Uuid>> = if user.permissions.production_read_all {
        None
    } else {
        Some(user.groups().to_vec())
    };

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM rework_tasks rt
         WHERE ($1::uuid[] IS NULL OR EXISTS(
             SELECT 1 FROM production_order_assignments a
             WHERE a.production_order_id=rt.production_order_id AND a.group_id = ANY($1)))",
    ).bind(scope_groups.clone()).fetch_one(&state.db).await?;

    let sql = format!(
        "SELECT {REWORK_COLS} FROM rework_tasks rt
         WHERE ($1::uuid[] IS NULL OR EXISTS(
             SELECT 1 FROM production_order_assignments a
             WHERE a.production_order_id=rt.production_order_id AND a.group_id = ANY($1)))
         ORDER BY rt.created_at DESC, rt.id LIMIT $2 OFFSET $3"
    );
    let items = sqlx::query_as::<_, ReworkTaskRow>(&sql)
        .bind(scope_groups).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn complete_rework(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<ReworkCompleteReq>,
) -> AppResult<Json<ReworkTaskRow>> {
    if !user.permissions.rework_write {
        return Err(forbidden("无权处理返工任务"));
    }
    if req.ok_qty < 0 || req.scrap_qty < 0 {
        return Err(unprocessable("合格数与报废数不能为负"));
    }
    let mut tx = state.db.begin().await?;
    let qty: i32 = sqlx::query_scalar("SELECT qty FROM rework_tasks WHERE id=$1 AND status='PENDING'")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| unprocessable("返工任务不存在或已完成"))?;
    if req.ok_qty + req.scrap_qty != qty {
        return Err(unprocessable("返工完成：合格数与报废数之和必须等于返工数量"));
    }
    let affected = sqlx::query(
        "UPDATE rework_tasks SET status='DONE', ok_qty=$1, scrap_qty=$2, version=version+1, updated_at=now()
         WHERE id=$3 AND version=$4 AND status='PENDING'",
    ).bind(req.ok_qty).bind(req.scrap_qty).bind(id).bind(req.version)
     .execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(crate::error::conflict("返工任务状态已变化，请刷新后重试"));
    }
    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "COMPLETE_REWORK_TASK",
        "rework_tasks", Some(id.to_string()), None,
        Some(serde_json::json!({"ok_qty": req.ok_qty, "scrap_qty": req.scrap_qty})), None,
    ).await?;
    tx.commit().await?;

    let sql = format!("SELECT {REWORK_COLS} FROM rework_tasks WHERE id=$1");
    let row = sqlx::query_as::<_, ReworkTaskRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

/// 返工报废可建立同规格补做需求（不修改生产单原始计划数量）。
pub async fn create_remake(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<RemakeReq>,
) -> AppResult<Json<serde_json::Value>> {
    if !user.permissions.rework_write {
        return Err(forbidden("无权限建立补做需求"));
    }
    if req.qty <= 0 {
        return Err(unprocessable("补做数量必须为正整数"));
    }
    let mut tx = state.db.begin().await?;
    let rt = sqlx::query_as::<_, (Uuid, Uuid, i32, Option<i32>)>(
        "SELECT production_order_id, production_order_spec_id, qty, scrap_qty FROM rework_tasks WHERE id=$1",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("返工任务不存在"))?;
    let scrap = rt.3.ok_or_else(|| unprocessable("返工任务未完成，不能建立补做需求"))?;
    if req.qty > scrap {
        return Err(unprocessable("补做数量不能超过报废数量"));
    }
    let rid = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO remake_requirements (id, rework_task_id, production_order_id, production_order_spec_id, qty, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    ).bind(rid).bind(id).bind(rt.0).bind(rt.1).bind(req.qty).bind(req.remark.as_deref().unwrap_or(""))
     .bind(user.account_id()).execute(&mut *tx).await?;
    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "CREATE_REMAKE_REQUIREMENT",
        "remake_requirements", Some(rid.to_string()), None,
        Some(serde_json::json!({"rework_task_id": id, "qty": req.qty})), None,
    ).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "id": rid })))
}

// ---------------------------------------------------------------------------
// 报工码解析（工人手机端：扫码/粘贴后解析规格与可选工序）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct ReportCodeInfo {
    pub code: String,
    pub production_order_id: Uuid,
    pub order_no: String,
    pub style_no: String,
    pub style_name: String,
    pub color_name: String,
    pub size_name: String,
    pub spec_id: Uuid,
    pub processes: Vec<ProcessOption>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ProcessOption {
    pub id: Uuid,
    pub name: String,
}

pub async fn report_code_info(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(code): Path<String>,
) -> AppResult<Json<ReportCodeInfo>> {
    if !user.permissions.report_self {
        return Err(forbidden("无权访问报工码"));
    }
    let row = sqlx::query_as::<_, (Uuid, String, String, String, String, String, Uuid, bool)>(
        "SELECT rc.production_order_id, po.order_no, po.style_no_snapshot, po.style_name_snapshot,
                spec.color_name_snapshot, spec.size_name_snapshot, spec.id, rc.is_active
         FROM report_codes rc
         JOIN production_orders po ON po.id = rc.production_order_id
         JOIN production_order_specs spec ON spec.id = rc.production_order_spec_id
         WHERE rc.code = $1",
    )
    .bind(code.trim())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| not_found("报工码无效"))?;
    if !row.7 {
        return Err(unprocessable("报工码已失效"));
    }
    let processes = sqlx::query_as::<_, ProcessOption>(
        "SELECT id, name FROM processes WHERE is_active=TRUE ORDER BY sort_order, code",
    )
    .fetch_all(&state.db)
    .await?;

    Ok(Json(ReportCodeInfo {
        code: code.trim().to_string(),
        production_order_id: row.0,
        order_no: row.1,
        style_no: row.2,
        style_name: row.3,
        color_name: row.4,
        size_name: row.5,
        spec_id: row.6,
        processes,
    }))
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/work-reports/self", post(self_report))
        .route("/report-codes/:code", get(report_code_info))
        .route("/work-reports/leader", post(leader_report))
        .route("/work-reports", get(list_reports))
        .route("/work-reports/:id/review", post(review_report))
        .route("/work-reports/:id/set-price", post(set_report_price))
        .route("/rework-tasks", get(list_rework))
        .route("/rework-tasks/:id/complete", post(complete_rework))
        .route("/rework-tasks/:id/remake", post(create_remake))
}
