use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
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

#[derive(Deserialize)]
pub struct CuttingQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    production_order_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct CreateCuttingReq {
    pub production_order_id: Uuid,
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub cut_qty: i32,
    pub cutter: Option<String>,
    pub remark: Option<String>,
}

pub async fn list_tasks(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<CuttingQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_cutting,
            user.permissions.manage_production,
            user.permissions.view_all_data,
            user.permissions.view_group_data,
        ],
        "查看裁床登记",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();
    // 组级数据范围：按生产单所属组过滤裁床任务
    let group_scope = user.group_scope();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cutting_tasks ct JOIN production_orders o ON o.id = ct.production_order_id
         WHERE ($1::text IS NULL OR ct.task_no ILIKE $1 OR o.order_no ILIKE $1)
           AND ($2::uuid IS NULL OR ct.production_order_id = $2)
           AND ($3::uuid[] IS NULL OR EXISTS (
               SELECT 1 FROM production_order_groups pog
               WHERE pog.production_order_id = ct.production_order_id AND pog.group_id = ANY($3)))",
    )
    .bind(&kw)
    .bind(q.production_order_id)
    .bind(&group_scope)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', ct.id, 'task_no', ct.task_no, 'production_order_id', ct.production_order_id,
            'order_no', o.order_no, 'style_name', s.name,
            'color_name', col.name, 'size_name', sz.name, 'cut_qty', ct.cut_qty,
            'cutter', ct.cutter, 'cut_at', ct.cut_at, 'status', ct.status, 'remark', ct.remark
         ) AS data
         FROM cutting_tasks ct
         JOIN production_orders o ON o.id = ct.production_order_id
         JOIN styles s ON s.id = o.style_id
         JOIN colors col ON col.id = ct.color_id
         JOIN sizes sz ON sz.id = ct.size_id
         WHERE ($1::text IS NULL OR ct.task_no ILIKE $1 OR o.order_no ILIKE $1)
           AND ($2::uuid IS NULL OR ct.production_order_id = $2)
           AND ($3::uuid[] IS NULL OR EXISTS (
               SELECT 1 FROM production_order_groups pog
               WHERE pog.production_order_id = ct.production_order_id AND pog.group_id = ANY($3)))
         ORDER BY ct.created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(&kw)
    .bind(q.production_order_id)
    .bind(&group_scope)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

pub async fn create_task(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateCuttingReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(
        user.permissions.manage_cutting || user.permissions.manage_production,
        "裁床登记",
    )?;
    if req.cut_qty <= 0 {
        return Err(AppError::BadRequest("裁床数量必须大于 0".into()));
    }

    let mut tx = state.db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM production_orders WHERE id = $1")
        .bind(req.production_order_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("生产单不存在".into()))?;
    if status != "CONFIRMED" {
        return Err(AppError::Conflict("仅已确认生产单可登记裁床".into()));
    }
    let spec_cnt: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM production_order_specs
         WHERE production_order_id = $1 AND color_id = $2 AND size_id = $3",
    )
    .bind(req.production_order_id)
    .bind(req.color_id)
    .bind(req.size_id)
    .fetch_one(&mut *tx)
    .await?;
    if spec_cnt == 0 {
        return Err(AppError::BadRequest("该颜色×尺码不在生产单规格矩阵内".into()));
    }

    let task_no = docno::next_no(&mut tx, "CT").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO cutting_tasks
         (task_no, production_order_id, color_id, size_id, cut_qty, cutter, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(&task_no)
    .bind(req.production_order_id)
    .bind(req.color_id)
    .bind(req.size_id)
    .bind(req.cut_qty)
    .bind(&req.cutter)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    audit::record(&mut tx, Some(user.account_id), "CREATE", "cutting_task", Some(&id.to_string()), json!({ "task_no": task_no })).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "task_no": task_no })))
}

pub async fn cancel_task(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(
        user.permissions.manage_cutting || user.permissions.manage_production,
        "裁床登记",
    )?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE cutting_tasks SET status = 'CANCELLED' WHERE id = $1 AND status = 'POSTED'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("任务不存在或已取消".into()));
    }
    audit::record(&mut tx, Some(user.account_id), "CANCEL", "cutting_task", Some(&id.to_string()), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/cutting-tasks", get(list_tasks).post(create_task))
        .route("/cutting-tasks/:id/cancel", post(cancel_task))
}
