use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audit;
use crate::auth::AuthUser;
use crate::error::{forbidden, not_found, unprocessable, AppResult};
use crate::modules::inventory::finished_move;
use crate::paging::Page;
use crate::state::AppState;
use crate::util::gen_no;

// ---------------------------------------------------------------------------
// 成品入库（关联有效生产单及规格行；计划数/报工数不自动等于入库数）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct InboundRow {
    pub id: Uuid,
    pub inbound_no: String,
    pub production_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub status: String,
    pub remark: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

const INBOUND_COLS: &str = "id, inbound_no, production_order_id, warehouse_id, status, remark, version, created_at";

#[derive(Debug, Deserialize)]
pub struct InboundLineInput {
    pub production_order_spec_id: Uuid,
    pub qty: i32,
    pub over_plan_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateInboundReq {
    pub production_order_id: Uuid,
    pub warehouse_id: Uuid,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
    pub lines: Vec<InboundLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct ListInboundQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub production_order_id: Option<Uuid>,
}

pub fn require_finished_write(user: &AuthUser) -> AppResult<()> {
    if user.permissions.finished_write {
        Ok(())
    } else {
        Err(forbidden("无权操作成品入库"))
    }
}

pub async fn list_inbounds(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListInboundQuery>,
) -> AppResult<Json<Page<InboundRow>>> {
    require_finished_write(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finished_inbounds WHERE ($1::uuid IS NULL OR production_order_id=$1)",
    ).bind(q.production_order_id).fetch_one(&state.db).await?;
    let sql = format!(
        "SELECT {INBOUND_COLS} FROM finished_inbounds WHERE ($1::uuid IS NULL OR production_order_id=$1)
         ORDER BY created_at DESC, id LIMIT $2 OFFSET $3"
    );
    let items = sqlx::query_as::<_, InboundRow>(&sql)
        .bind(q.production_order_id).bind(page_size).bind(offset).fetch_all(&state.db).await?;
    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn create_inbound(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateInboundReq>,
) -> AppResult<Json<InboundRow>> {
    require_finished_write(&user)?;
    if req.lines.is_empty() {
        return Err(unprocessable("入库明细不能为空"));
    }
    let mut tx = state.db.begin().await?;

    if let Some(key) = &req.idempotency_key {
        let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM finished_inbounds WHERE idempotency_key=$1")
            .bind(key).fetch_optional(&mut *tx).await?;
        if let Some(id) = existing {
            tx.commit().await?;
            let sql = format!("SELECT {INBOUND_COLS} FROM finished_inbounds WHERE id=$1");
            return Ok(Json(sqlx::query_as::<_, InboundRow>(&sql).bind(id).fetch_one(&state.db).await?));
        }
    }

    let order = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT style_id, status FROM production_orders WHERE id=$1",
    ).bind(req.production_order_id).fetch_optional(&mut *tx).await?
     .ok_or_else(|| not_found("生产单不存在"))?;
    if !matches!(order.1.as_str(), "DRAFT" | "CONFIRMED") {
        return Err(unprocessable("只能关联有效生产单"));
    }
    let style_id = order.0;
    let wh_ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM warehouses WHERE id=$1 AND is_active)")
        .bind(req.warehouse_id).fetch_one(&mut *tx).await?;
    if !wh_ok {
        return Err(unprocessable("仓库不存在或已停用"));
    }

    let id = Uuid::new_v4();
    let inbound_no = gen_no("FI");
    sqlx::query(
        "INSERT INTO finished_inbounds (id, inbound_no, production_order_id, warehouse_id, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    ).bind(id).bind(&inbound_no).bind(req.production_order_id).bind(req.warehouse_id)
     .bind(req.remark.as_deref().unwrap_or("")).bind(req.idempotency_key.as_deref()).bind(user.account_id())
     .execute(&mut *tx).await?;

    for l in &req.lines {
        if l.qty <= 0 {
            return Err(unprocessable("入库数量必须为正整数"));
        }
        let spec = sqlx::query_as::<_, (Uuid, Uuid, String, String, String, i32)>(
            "SELECT color_id, size_id, color_name_snapshot, size_name_snapshot, size_code_snapshot, plan_qty
             FROM production_order_specs WHERE id=$1 AND production_order_id=$2",
        ).bind(l.production_order_spec_id).bind(req.production_order_id).fetch_optional(&mut *tx).await?
         .ok_or_else(|| not_found("生产单规格不存在"))?;
        let style_no: String = sqlx::query_scalar("SELECT style_no_snapshot FROM production_orders WHERE id=$1")
            .bind(req.production_order_id).fetch_one(&mut *tx).await?;
        let color_code: String = sqlx::query_scalar("SELECT color_code_snapshot FROM production_order_specs WHERE id=$1")
            .bind(l.production_order_spec_id).fetch_one(&mut *tx).await?;

        // 已入库数量 vs 计划数量：超过计划必须填写原因
        let already: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(fil.qty),0) FROM finished_inbound_lines fil
             JOIN finished_inbounds fi ON fi.id = fil.inbound_id
             WHERE fil.production_order_spec_id=$1 AND fi.status='POSTED'",
        ).bind(l.production_order_spec_id).fetch_one(&mut *tx).await?;
        if already as i32 + l.qty > spec.5
            && l.over_plan_reason.as_deref().map(str::trim).unwrap_or("").is_empty()
        {
            return Err(unprocessable("入库数量超过计划数量，必须填写原因"));
        }

        sqlx::query(
            "INSERT INTO finished_inbound_lines
             (inbound_id, production_order_spec_id, style_id, color_id, size_id,
              style_no_snapshot, color_name_snapshot, size_name_snapshot, qty, over_plan_reason)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        ).bind(id).bind(l.production_order_spec_id).bind(style_id).bind(spec.0).bind(spec.1)
         .bind(&style_no).bind(&spec.2).bind(&spec.3).bind(l.qty)
         .bind(l.over_plan_reason.as_deref().unwrap_or("")).execute(&mut *tx).await?;
        let _ = color_code;
    }

    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "CREATE_FINISHED_INBOUND",
        "finished_inbounds", Some(id.to_string()), None, Some(serde_json::json!({"inbound_no": inbound_no})), None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {INBOUND_COLS} FROM finished_inbounds WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, InboundRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

/// 入库过账：原子更新成品结存、库存流水、单据状态和审计。
pub async fn post_inbound(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<InboundRow>> {
    require_finished_write(&user)?;
    let mut tx = state.db.begin().await?;
    let r = sqlx::query_as::<_, (String, Uuid, String)>(
        "SELECT inbound_no, warehouse_id, status FROM finished_inbounds WHERE id=$1 FOR UPDATE",
    ).bind(id).fetch_optional(&mut *tx).await?.ok_or_else(|| not_found("入库单不存在"))?;
    if r.2 != "DRAFT" {
        return Err(unprocessable("入库单已过账"));
    }
    let (inbound_no, warehouse_id) = (r.0.clone(), r.1);

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, i32)>(
        "SELECT style_id, color_id, size_id, qty FROM finished_inbound_lines WHERE inbound_id=$1",
    ).bind(id).fetch_all(&mut *tx).await?;
    if lines.is_empty() {
        return Err(unprocessable("入库单无明细"));
    }
    for (style_id, color_id, size_id, qty) in &lines {
        finished_move(&mut tx, warehouse_id, *style_id, *color_id, *size_id, "IN", *qty,
            "FINISHED_INBOUND", Some(id), &inbound_no, "", user.account_id()).await?;
    }

    sqlx::query("UPDATE finished_inbounds SET status='POSTED', posted_at=now(), version=version+1, updated_at=now() WHERE id=$1")
        .bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, Some(user.account_id()), user.display_name(), "POST_FINISHED_INBOUND",
        "finished_inbounds", Some(id.to_string()), None, None, None).await?;
    tx.commit().await?;

    let sql = format!("SELECT {INBOUND_COLS} FROM finished_inbounds WHERE id=$1");
    Ok(Json(sqlx::query_as::<_, InboundRow>(&sql).bind(id).fetch_one(&state.db).await?))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/finished-inbounds", get(list_inbounds).post(create_inbound))
        .route("/finished-inbounds/:id/post", post(post_inbound))
}
