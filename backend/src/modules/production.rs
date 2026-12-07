use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{bad_request, conflict, forbidden, not_found, unprocessable, AppResult};
use crate::paging::Page;
use crate::state::AppState;
use crate::util::{gen_no, gen_report_code};
use crate::audit;

// ---------------------------------------------------------------------------
// 模型
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ProductionOrderRow {
    pub id: Uuid,
    pub order_no: String,
    pub source: String,
    pub flow: String,
    pub style_id: Option<Uuid>,
    pub style_no_snapshot: String,
    pub style_name_snapshot: String,
    pub plan_due_date: Option<NaiveDate>,
    pub status: String,
    pub remark: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SpecRow {
    pub id: Uuid,
    pub production_order_id: Uuid,
    pub color_id: Option<Uuid>,
    pub color_code_snapshot: String,
    pub color_name_snapshot: String,
    pub size_id: Option<Uuid>,
    pub size_code_snapshot: String,
    pub size_name_snapshot: String,
    pub plan_qty: i32,
    pub version: i32,
}

#[derive(Debug, Serialize)]
pub struct ProductionOrderDetail {
    #[serde(flatten)]
    pub order: ProductionOrderRow,
    pub specs: Vec<SpecRow>,
    pub group_ids: Vec<Uuid>,
    pub employee_ids: Vec<Uuid>,
}

const ORDER_COLS: &str = "id, order_no, source, flow, style_id, style_no_snapshot, style_name_snapshot, \
     plan_due_date, status, remark, version, created_at, updated_at";

const SPEC_COLS: &str = "id, production_order_id, color_id, color_code_snapshot, color_name_snapshot, \
     size_id, size_code_snapshot, size_name_snapshot, plan_qty, version";

// ---------------------------------------------------------------------------
// 请求模型
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SpecInput {
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub plan_qty: i32,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrderReq {
    pub source: String,
    pub flow: Option<String>,
    pub style_id: Uuid,
    pub plan_due_date: Option<NaiveDate>,
    pub remark: Option<String>,
    #[serde(default)]
    pub specs: Vec<SpecInput>,
    #[serde(default)]
    pub group_ids: Vec<Uuid>,
    #[serde(default)]
    pub employee_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateOrderReq {
    pub plan_due_date: Option<NaiveDate>,
    pub remark: Option<String>,
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct VersionReq {
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct UpsertSpecReq {
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub plan_qty: i32,
    pub version: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct AssignReq {
    #[serde(default)]
    pub group_ids: Vec<Uuid>,
    #[serde(default)]
    pub employee_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ListOrdersQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub style_id: Option<Uuid>,
    pub keyword: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReportCodeReq {
    pub spec_id: Uuid,
}

// ---------------------------------------------------------------------------
// 权限与数据范围
// ---------------------------------------------------------------------------

fn require_production_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.production_write {
        Ok(())
    } else {
        Err(forbidden("无权管理生产单"))
    }
}

/// 组装当前用户可见的生产单过滤条件：返回 None 表示全厂可见，返回 Some(groups) 表示仅限这些组。
fn order_scope(user: &AuthUser) -> AppResult<Option<Vec<Uuid>>> {
    if user.permissions.production_read_all {
        Ok(None)
    } else if user.permissions.production_read_group {
        Ok(Some(user.groups().to_vec()))
    } else {
        Err(forbidden("无权查看生产单"))
    }
}

async fn can_access_order(state: &AppState, user: &AuthUser, order_id: Uuid) -> AppResult<bool> {
    if user.permissions.production_read_all {
        return Ok(true);
    }
    if user.permissions.production_read_group {
        let groups = user.groups();
        if groups.is_empty() {
            return Ok(false);
        }
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM production_order_assignments
             WHERE production_order_id=$1 AND group_id = ANY($2))",
        )
        .bind(order_id)
        .bind(groups.to_vec())
        .fetch_one(&state.db)
        .await?;
        return Ok(ok);
    }
    Ok(false)
}

async fn load_order(pool: &sqlx::PgPool, id: Uuid) -> AppResult<ProductionOrderRow> {
    let sql = format!("SELECT {ORDER_COLS} FROM production_orders WHERE id=$1");
    sqlx::query_as::<_, ProductionOrderRow>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| not_found("生产单不存在"))
}

async fn load_specs(pool: &sqlx::PgPool, order_id: Uuid) -> AppResult<Vec<SpecRow>> {
    let sql = format!(
        "SELECT {SPEC_COLS} FROM production_order_specs WHERE production_order_id=$1 ORDER BY color_code_snapshot, size_code_snapshot, id"
    );
    Ok(sqlx::query_as::<_, SpecRow>(&sql).bind(order_id).fetch_all(pool).await?)
}

async fn load_assignments(state: &AppState, order_id: Uuid) -> AppResult<(Vec<Uuid>, Vec<Uuid>)> {
    let group_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT group_id FROM production_order_assignments WHERE production_order_id=$1 AND group_id IS NOT NULL",
    )
    .bind(order_id).fetch_all(&state.db).await?;
    let employee_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT employee_id FROM production_order_assignments WHERE production_order_id=$1 AND employee_id IS NOT NULL",
    )
    .bind(order_id).fetch_all(&state.db).await?;
    Ok((group_ids, employee_ids))
}

async fn build_detail(state: &AppState, id: Uuid) -> AppResult<ProductionOrderDetail> {
    let order = load_order(&state.db, id).await?;
    let specs = load_specs(&state.db, id).await?;
    let (group_ids, employee_ids) = load_assignments(state, id).await?;
    Ok(ProductionOrderDetail { order, specs, group_ids, employee_ids })
}

// ---------------------------------------------------------------------------
// 生产单
// ---------------------------------------------------------------------------

pub async fn list_orders(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListOrdersQuery>,
) -> AppResult<Json<Page<ProductionOrderRow>>> {
    let scope = order_scope(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let keyword = q.keyword.map(|k| format!("%{}%", k.trim()));

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM production_orders po
         WHERE ($1::text IS NULL OR po.status=$1)
           AND ($2::uuid IS NULL OR po.style_id=$2)
           AND ($3::text IS NULL OR po.order_no ILIKE $3 OR po.style_no_snapshot ILIKE $3)
           AND ($4::uuid[] IS NULL OR EXISTS(
                 SELECT 1 FROM production_order_assignments a
                 WHERE a.production_order_id=po.id AND a.group_id = ANY($4)))",
    )
    .bind(q.status.as_deref()).bind(q.style_id).bind(keyword.as_deref()).bind(scope.clone())
    .fetch_one(&state.db).await?;

    let sql = format!(
        "SELECT {ORDER_COLS} FROM production_orders po
         WHERE ($1::text IS NULL OR po.status=$1)
           AND ($2::uuid IS NULL OR po.style_id=$2)
           AND ($3::text IS NULL OR po.order_no ILIKE $3 OR po.style_no_snapshot ILIKE $3)
           AND ($4::uuid[] IS NULL OR EXISTS(
                 SELECT 1 FROM production_order_assignments a
                 WHERE a.production_order_id=po.id AND a.group_id = ANY($4)))
         ORDER BY po.created_at DESC, po.id LIMIT $5 OFFSET $6"
    );
    let items = sqlx::query_as::<_, ProductionOrderRow>(&sql)
        .bind(q.status.as_deref()).bind(q.style_id).bind(keyword.as_deref()).bind(scope)
        .bind(page_size).bind(offset).fetch_all(&state.db).await?;

    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn create_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateOrderReq>,
) -> AppResult<Json<ProductionOrderDetail>> {
    require_production_write(&user)?;
    if !matches!(req.source.as_str(), "ORDER" | "STOCK" | "REORDER") {
        return Err(bad_request("来源必须为 ORDER/STOCK/REORDER"));
    }
    let flow = req.flow.clone().unwrap_or_else(|| "QUICK".to_string());
    if !matches!(flow.as_str(), "QUICK" | "STANDARD") {
        return Err(bad_request("流程必须为 QUICK 或 STANDARD"));
    }
    if flow == "STANDARD" && req.plan_due_date.is_none() {
        return Err(unprocessable("标准流程必须填写计划交期"));
    }

    // 款号必须存在且启用
    let style = sqlx::query_as::<_, (String, String, bool)>(
        "SELECT code, name, is_active FROM styles WHERE id=$1",
    )
    .bind(req.style_id).fetch_optional(&state.db).await?
    .ok_or_else(|| not_found("款号不存在"))?;
    if !style.2 {
        return Err(unprocessable("款号已停用，不能用于新单"));
    }

    let id = Uuid::new_v4();
    let order_no = gen_no("PO");
    let mut tx = state.db.begin().await?;

    sqlx::query(
        "INSERT INTO production_orders
         (id, order_no, source, flow, style_id, style_no_snapshot, style_name_snapshot, plan_due_date, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
    )
    .bind(id).bind(&order_no).bind(&req.source).bind(&flow)
    .bind(req.style_id).bind(&style.0).bind(&style.1)
    .bind(req.plan_due_date).bind(req.remark.as_deref().unwrap_or(""))
    .bind(user.account_id())
    .execute(&mut *tx).await?;

    for s in &req.specs {
        if s.plan_qty < 0 {
            return Err(unprocessable("计划数量不能为负"));
        }
        insert_or_update_spec(&mut tx, id, s).await?;
    }

    for g in &req.group_ids {
        sqlx::query("INSERT INTO production_order_assignments (production_order_id, group_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(id).bind(g).execute(&mut *tx).await?;
    }
    for e in &req.employee_ids {
        sqlx::query("INSERT INTO production_order_assignments (production_order_id, employee_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(id).bind(e).execute(&mut *tx).await?;
    }

    audit::record(
        &mut tx, Some(user.account_id()), user.display_name(), "CREATE_PRODUCTION_ORDER",
        "production_orders", Some(id.to_string()), None,
        Some(serde_json::json!({ "order_no": order_no, "style_id": req.style_id, "flow": flow })), None,
    ).await?;
    tx.commit().await?;

    Ok(Json(build_detail(&state, id).await?))
}

async fn insert_or_update_spec(
    tx: &mut sqlx::PgConnection,
    order_id: Uuid,
    s: &SpecInput,
) -> AppResult<()> {
    let color = sqlx::query_as::<_, (String, String, bool)>("SELECT code, name, is_active FROM colors WHERE id=$1")
        .bind(s.color_id).fetch_optional(&mut *tx).await?
        .ok_or_else(|| not_found("颜色不存在"))?;
    if !color.2 {
        return Err(unprocessable("颜色已停用，不能用于新单"));
    }
    let size = sqlx::query_as::<_, (String, String, bool)>("SELECT code, name, is_active FROM sizes WHERE id=$1")
        .bind(s.size_id).fetch_optional(&mut *tx).await?
        .ok_or_else(|| not_found("尺码不存在"))?;
    if !size.2 {
        return Err(unprocessable("尺码已停用，不能用于新单"));
    }

    sqlx::query(
        "INSERT INTO production_order_specs
         (production_order_id, color_id, color_code_snapshot, color_name_snapshot,
          size_id, size_code_snapshot, size_name_snapshot, plan_qty)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (production_order_id, color_id, size_id)
         DO UPDATE SET plan_qty = EXCLUDED.plan_qty, version = production_order_specs.version + 1, updated_at = now()",
    )
    .bind(order_id).bind(s.color_id).bind(&color.0).bind(&color.1)
    .bind(s.size_id).bind(&size.0).bind(&size.1).bind(s.plan_qty)
    .execute(&mut *tx).await?;
    Ok(())
}

pub async fn get_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<ProductionOrderDetail>> {
    if !can_access_order(&state, &user, id).await? {
        return Err(forbidden("无权查看该生产单"));
    }
    Ok(Json(build_detail(&state, id).await?))
}

pub async fn update_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateOrderReq>,
) -> AppResult<Json<ProductionOrderDetail>> {
    require_production_write(&user)?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE production_orders SET plan_due_date=COALESCE($1, plan_due_date), remark=COALESCE($2, remark),
         version=version+1, updated_at=now()
         WHERE id=$3 AND version=$4 AND status IN ('DRAFT','CONFIRMED')",
    )
    .bind(req.plan_due_date).bind(req.remark.as_deref()).bind(id).bind(req.version)
    .execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("生产单已被修改、已关闭或不存在，请刷新后重试"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "UPDATE_PRODUCTION_ORDER",
        "production_orders", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;
    Ok(Json(build_detail(&state, id).await?))
}

pub async fn confirm_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<VersionReq>,
) -> AppResult<Json<ProductionOrderDetail>> {
    require_production_write(&user)?;
    let mut tx = state.db.begin().await?;
    let flow: String = sqlx::query_scalar("SELECT flow FROM production_orders WHERE id=$1")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("生产单不存在"))?;
    if flow == "STANDARD" {
        let due: Option<NaiveDate> = sqlx::query_scalar("SELECT plan_due_date FROM production_orders WHERE id=$1")
            .bind(id).fetch_one(&mut *tx).await?;
        if due.is_none() {
            return Err(unprocessable("标准流程必须填写计划交期"));
        }
    }
    let affected = sqlx::query(
        "UPDATE production_orders SET status='CONFIRMED', version=version+1, updated_at=now()
         WHERE id=$1 AND version=$2 AND status='DRAFT'",
    ).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("生产单状态已变化，无法确认"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CONFIRM_PRODUCTION_ORDER",
        "production_orders", Some(id.to_string()), None, Some(serde_json::json!({"status":"CONFIRMED"})), None).await?;
    tx.commit().await?;
    Ok(Json(build_detail(&state, id).await?))
}

pub async fn close_order(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<VersionReq>,
) -> AppResult<Json<ProductionOrderDetail>> {
    require_production_write(&user)?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE production_orders SET status='CLOSED', version=version+1, updated_at=now()
         WHERE id=$1 AND version=$2 AND status IN ('DRAFT','CONFIRMED')",
    ).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("生产单状态已变化，无法关闭"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CLOSE_PRODUCTION_ORDER",
        "production_orders", Some(id.to_string()), None, Some(serde_json::json!({"status":"CLOSED"})), None).await?;
    tx.commit().await?;
    Ok(Json(build_detail(&state, id).await?))
}

pub async fn upsert_spec(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpsertSpecReq>,
) -> AppResult<Json<ProductionOrderDetail>> {
    require_production_write(&user)?;
    if req.plan_qty < 0 {
        return Err(unprocessable("计划数量不能为负"));
    }
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM production_orders WHERE id=$1")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("生产单不存在"))?;
    if !matches!(status.as_str(), "DRAFT" | "CONFIRMED") {
        return Err(unprocessable("生产单已关闭，不能调整规格"));
    }
    insert_or_update_spec(&mut tx, id, &SpecInput {
        color_id: req.color_id, size_id: req.size_id, plan_qty: req.plan_qty,
    }).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "UPSERT_PRODUCTION_SPEC",
        "production_order_specs", Some(id.to_string()), None,
        Some(serde_json::json!({"color_id": req.color_id, "size_id": req.size_id, "plan_qty": req.plan_qty})), None).await?;
    tx.commit().await?;
    Ok(Json(build_detail(&state, id).await?))
}

pub async fn set_assignments(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<AssignReq>,
) -> AppResult<Json<ProductionOrderDetail>> {
    require_production_write(&user)?;
    let mut tx = state.db.begin().await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM production_orders WHERE id=$1)")
        .bind(id).fetch_one(&mut *tx).await?;
    if !exists {
        return Err(not_found("生产单不存在"));
    }
    sqlx::query("DELETE FROM production_order_assignments WHERE production_order_id=$1")
        .bind(id).execute(&mut *tx).await?;
    for g in &req.group_ids {
        sqlx::query("INSERT INTO production_order_assignments (production_order_id, group_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(id).bind(g).execute(&mut *tx).await?;
    }
    for e in &req.employee_ids {
        sqlx::query("INSERT INTO production_order_assignments (production_order_id, employee_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(id).bind(e).execute(&mut *tx).await?;
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "SET_PRODUCTION_ASSIGNMENTS",
        "production_orders", Some(id.to_string()), None,
        Some(serde_json::json!({"group_ids": req.group_ids, "employee_ids": req.employee_ids})), None).await?;
    tx.commit().await?;
    Ok(Json(build_detail(&state, id).await?))
}

/// 为指定规格签发报工码（绑定生产单规格）。
pub async fn create_report_code(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<ReportCodeReq>,
) -> AppResult<Json<serde_json::Value>> {
    require_production_write(&user)?;
    let belongs: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM production_order_specs WHERE id=$1 AND production_order_id=$2)",
    ).bind(req.spec_id).bind(id).fetch_one(&state.db).await?;
    if !belongs {
        return Err(unprocessable("规格不属于该生产单"));
    }
    let code = gen_report_code();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO report_codes (code, production_order_id, production_order_spec_id, created_by)
         VALUES ($1,$2,$3,$4)",
    ).bind(&code).bind(id).bind(req.spec_id).bind(user.account_id()).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_REPORT_CODE",
        "report_codes", Some(code.clone()), None, None, None).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "code": code })))
}

// ---------------------------------------------------------------------------
// 裁床
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CuttingTaskRow {
    pub id: Uuid,
    pub task_no: String,
    pub production_order_id: Uuid,
    pub style_no_snapshot: String,
    pub plan_cut_qty: i32,
    pub actual_cut_qty: Option<i32>,
    pub status: String,
    pub remark: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const CUTTING_COLS: &str = "id, task_no, production_order_id, style_no_snapshot, plan_cut_qty, \
     actual_cut_qty, status, remark, version, created_at, updated_at";

#[derive(Debug, Deserialize)]
pub struct CreateCuttingReq {
    pub production_order_id: Uuid,
    pub plan_cut_qty: i32,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CompleteCuttingReq {
    pub actual_cut_qty: i32,
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct CorrectCuttingReq {
    pub reason: String,
    pub delta_qty: i32,
}

pub async fn list_cutting(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListOrdersQuery>,
) -> AppResult<Json<Page<CuttingTaskRow>>> {
    if !user.permissions.cutting_read {
        return Err(forbidden("无权查看裁床任务"));
    }
    let scope = order_scope(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cutting_tasks c
         WHERE ($1::uuid[] IS NULL OR EXISTS(
             SELECT 1 FROM production_order_assignments a
             WHERE a.production_order_id=c.production_order_id AND a.group_id = ANY($1)))",
    ).bind(scope.clone()).fetch_one(&state.db).await?;

    let sql = format!(
        "SELECT {CUTTING_COLS} FROM cutting_tasks c
         WHERE ($1::uuid[] IS NULL OR EXISTS(
             SELECT 1 FROM production_order_assignments a
             WHERE a.production_order_id=c.production_order_id AND a.group_id = ANY($1)))
         ORDER BY c.created_at DESC, c.id LIMIT $2 OFFSET $3"
    );
    let items = sqlx::query_as::<_, CuttingTaskRow>(&sql)
        .bind(scope).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn create_cutting(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateCuttingReq>,
) -> AppResult<Json<CuttingTaskRow>> {
    if !user.permissions.cutting_write {
        return Err(forbidden("无权创建裁床任务"));
    }
    if req.plan_cut_qty <= 0 {
        return Err(unprocessable("计划裁片数必须为正整数"));
    }
    let order = load_order(&state.db, req.production_order_id).await?;
    if !matches!(order.status.as_str(), "DRAFT" | "CONFIRMED") {
        return Err(unprocessable("只能关联进行中的生产单"));
    }
    let id = Uuid::new_v4();
    let task_no = gen_no("CUT");
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO cutting_tasks (id, task_no, production_order_id, style_no_snapshot, plan_cut_qty, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    ).bind(id).bind(&task_no).bind(req.production_order_id).bind(&order.style_no_snapshot)
     .bind(req.plan_cut_qty).bind(req.remark.as_deref().unwrap_or("")).bind(user.account_id())
     .execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_CUTTING_TASK",
        "cutting_tasks", Some(id.to_string()), None,
        Some(serde_json::json!({"task_no": task_no, "plan_cut_qty": req.plan_cut_qty})), None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {CUTTING_COLS} FROM cutting_tasks WHERE id=$1");
    let row = sqlx::query_as::<_, CuttingTaskRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

pub async fn complete_cutting(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<CompleteCuttingReq>,
) -> AppResult<Json<CuttingTaskRow>> {
    if !user.permissions.cutting_write {
        return Err(forbidden("无权完成裁床任务"));
    }
    if req.actual_cut_qty < 0 {
        return Err(unprocessable("实际裁片数不能为负"));
    }
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE cutting_tasks SET actual_cut_qty=$1, status='COMPLETED', completed_at=now(),
         version=version+1, updated_at=now() WHERE id=$2 AND version=$3 AND status='PENDING'",
    ).bind(req.actual_cut_qty).bind(id).bind(req.version).execute(&mut *tx).await?.rows_affected();
    if affected == 0 {
        return Err(conflict("裁床任务已被处理或版本冲突"));
    }
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "COMPLETE_CUTTING_TASK",
        "cutting_tasks", Some(id.to_string()), None,
        Some(serde_json::json!({"actual_cut_qty": req.actual_cut_qty})), None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {CUTTING_COLS} FROM cutting_tasks WHERE id=$1");
    let row = sqlx::query_as::<_, CuttingTaskRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

/// 已完成实裁数不可直接覆盖，通过追加更正记录处理（必须填写原因）。
pub async fn correct_cutting(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<CorrectCuttingReq>,
) -> AppResult<Json<CuttingTaskRow>> {
    if !user.permissions.cutting_write {
        return Err(forbidden("无权限更正裁床任务"));
    }
    if req.reason.trim().is_empty() {
        return Err(unprocessable("更正必须填写原因"));
    }
    if req.delta_qty == 0 {
        return Err(unprocessable("更正数量不能为 0"));
    }
    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM cutting_tasks WHERE id=$1")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("裁床任务不存在"))?;
    if status != "COMPLETED" {
        return Err(unprocessable("仅已完成的裁床任务可更正"));
    }
    sqlx::query(
        "INSERT INTO cutting_corrections (cutting_task_id, delta_qty, reason, created_by) VALUES ($1,$2,$3,$4)",
    ).bind(id).bind(req.delta_qty).bind(req.reason.trim()).bind(user.account_id())
     .execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE cutting_tasks SET actual_cut_qty = GREATEST(0, COALESCE(actual_cut_qty,0) + $1),
         version=version+1, updated_at=now() WHERE id=$2",
    ).bind(req.delta_qty).bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CORRECT_CUTTING_TASK",
        "cutting_tasks", Some(id.to_string()), None,
        Some(serde_json::json!({"delta_qty": req.delta_qty, "reason": req.reason})), None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {CUTTING_COLS} FROM cutting_tasks WHERE id=$1");
    let row = sqlx::query_as::<_, CuttingTaskRow>(&sql).bind(id).fetch_one(&state.db).await?;
    Ok(Json(row))
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/production-orders", get(list_orders).post(create_order))
        .route("/production-orders/:id", get(get_order).patch(update_order))
        .route("/production-orders/:id/confirm", post(confirm_order))
        .route("/production-orders/:id/close", post(close_order))
        .route("/production-orders/:id/specs", post(upsert_spec))
        .route("/production-orders/:id/assignments", post(set_assignments))
        .route("/production-orders/:id/report-codes", post(create_report_code))
        .route("/cutting-tasks", get(list_cutting).post(create_cutting))
        .route("/cutting-tasks/:id/complete", post(complete_cutting))
        .route("/cutting-tasks/:id/correct", post(correct_cutting))
}
