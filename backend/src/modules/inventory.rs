use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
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

/// 材料库存变动：UPSERT 累加并把流水写入 material_txns（与调用方同事务）
pub async fn apply_material_stock(
    conn: &mut sqlx::PgConnection,
    material_id: Uuid,
    warehouse_id: Uuid,
    delta: Decimal,
    source_type: &str,
    source_id: Option<Uuid>,
    created_by: Option<Uuid>,
    remark: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO material_stocks (material_id, warehouse_id, qty)
         VALUES ($1, $2, $3)
         ON CONFLICT (material_id, warehouse_id)
         DO UPDATE SET qty = material_stocks.qty + EXCLUDED.qty,
                       version = material_stocks.version + 1",
    )
    .bind(material_id)
    .bind(warehouse_id)
    .bind(delta)
    .execute(&mut *conn)
    .await?;

    let qty: Decimal =
        sqlx::query_scalar("SELECT qty FROM material_stocks WHERE material_id = $1 AND warehouse_id = $2")
            .bind(material_id)
            .bind(warehouse_id)
            .fetch_one(&mut *conn)
            .await?;
    if qty < Decimal::ZERO {
        return Err(AppError::Conflict("库存不足".into()));
    }

    let direction = if delta >= Decimal::ZERO { "IN" } else { "OUT" };
    let txn_no = docno::next_no(conn, "MTX").await?;
    sqlx::query(
        "INSERT INTO material_txns
         (txn_no, material_id, warehouse_id, direction, qty, source_type, source_id, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(&txn_no)
    .bind(material_id)
    .bind(warehouse_id)
    .bind(direction)
    .bind(delta.abs())
    .bind(source_type)
    .bind(source_id)
    .bind(remark)
    .bind(created_by)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct StockQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    material_id: Option<Uuid>,
    warehouse_id: Option<Uuid>,
}

pub async fn list_material_stocks(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<StockQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_inventory,
            user.permissions.view_all_data,
            user.permissions.manage_purchase,
        ],
        "查看材料库存",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM material_stocks ms
         JOIN materials m ON m.id = ms.material_id
         JOIN warehouses w ON w.id = ms.warehouse_id
         WHERE ($1::text IS NULL OR m.code ILIKE $1 OR m.name ILIKE $1)
           AND ($2::uuid IS NULL OR ms.material_id = $2)
           AND ($3::uuid IS NULL OR ms.warehouse_id = $3)",
    )
    .bind(&kw)
    .bind(q.material_id)
    .bind(q.warehouse_id)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'material_id', ms.material_id, 'material_code', m.code, 'material_name', m.name,
            'spec', m.spec, 'unit', m.unit,
            'warehouse_id', ms.warehouse_id, 'warehouse_name', w.name,
            'qty', ms.qty::text
         ) AS data
         FROM material_stocks ms
         JOIN materials m ON m.id = ms.material_id
         JOIN warehouses w ON w.id = ms.warehouse_id
         WHERE ($1::text IS NULL OR m.code ILIKE $1 OR m.name ILIKE $1)
           AND ($2::uuid IS NULL OR ms.material_id = $2)
           AND ($3::uuid IS NULL OR ms.warehouse_id = $3)
         ORDER BY m.code, w.name LIMIT $4 OFFSET $5",
    )
    .bind(&kw)
    .bind(q.material_id)
    .bind(q.warehouse_id)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct TxnQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    material_id: Option<Uuid>,
    warehouse_id: Option<Uuid>,
}

pub async fn list_material_txns(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<TxnQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_inventory,
            user.permissions.view_all_data,
            user.permissions.manage_purchase,
        ],
        "查看材料流水",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM material_txns t
         JOIN materials m ON m.id = t.material_id
         WHERE ($1::text IS NULL OR t.txn_no ILIKE $1 OR m.code ILIKE $1 OR m.name ILIKE $1)
           AND ($2::uuid IS NULL OR t.material_id = $2)
           AND ($3::uuid IS NULL OR t.warehouse_id = $3)",
    )
    .bind(&kw)
    .bind(q.material_id)
    .bind(q.warehouse_id)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', t.id, 'txn_no', t.txn_no,
            'material_id', t.material_id, 'material_code', m.code, 'material_name', m.name,
            'warehouse_id', t.warehouse_id, 'warehouse_name', w.name,
            'direction', t.direction, 'qty', t.qty::text,
            'source_type', t.source_type, 'source_id', t.source_id,
            'remark', t.remark, 'created_at', t.created_at
         ) AS data
         FROM material_txns t
         JOIN materials m ON m.id = t.material_id
         JOIN warehouses w ON w.id = t.warehouse_id
         WHERE ($1::text IS NULL OR t.txn_no ILIKE $1 OR m.code ILIKE $1 OR m.name ILIKE $1)
           AND ($2::uuid IS NULL OR t.material_id = $2)
           AND ($3::uuid IS NULL OR t.warehouse_id = $3)
         ORDER BY t.created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(&kw)
    .bind(q.material_id)
    .bind(q.warehouse_id)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

const TRANSFER_SELECT: &str = "jsonb_build_object(
    'id', t.id, 'transfer_no', t.transfer_no,
    'from_warehouse_id', t.from_warehouse_id, 'from_warehouse_name', fw.name,
    'to_warehouse_id', t.to_warehouse_id, 'to_warehouse_name', tw.name,
    'status', t.status, 'remark', t.remark, 'created_at', t.created_at, 'posted_at', t.posted_at
)";

fn transfer_from() -> &'static str {
    "FROM material_transfers t
     JOIN warehouses fw ON fw.id = t.from_warehouse_id
     JOIN warehouses tw ON tw.id = t.to_warehouse_id"
}

async fn load_transfer_json(exec: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let sql = format!(
        "SELECT ({}) || jsonb_build_object(
            'lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
                'id', tl.id, 'material_id', tl.material_id,
                'material_code', m.code, 'material_name', m.name, 'qty', tl.qty::text)
                ORDER BY m.code) FROM material_transfer_lines tl
                JOIN materials m ON m.id = tl.material_id
                WHERE tl.transfer_id = t.id), '[]'::jsonb)
         ) AS data {} WHERE t.id = $1",
        TRANSFER_SELECT,
        transfer_from()
    );
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(exec)
        .await?
        .ok_or_else(|| AppError::NotFound("调拨单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

#[derive(Deserialize)]
pub struct TransferQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    status: Option<String>,
}

pub async fn list_material_transfers(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<TransferQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_inventory,
            user.permissions.view_all_data,
            user.permissions.manage_purchase,
        ],
        "查看调拨单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR t.transfer_no ILIKE $1)
            AND ($2::text IS NULL OR t.status = $2)",
        transfer_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR t.transfer_no ILIKE $1)
            AND ($2::text IS NULL OR t.status = $2)
         ORDER BY t.created_at DESC LIMIT $3 OFFSET $4",
        TRANSFER_SELECT,
        transfer_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

pub async fn get_material_transfer(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_inventory,
            user.permissions.view_all_data,
            user.permissions.manage_purchase,
        ],
        "查看调拨单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_transfer_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct TransferLineReq {
    pub material_id: Uuid,
    pub qty: Decimal,
}

#[derive(Deserialize)]
pub struct CreateTransferReq {
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    pub remark: Option<String>,
    pub lines: Vec<TransferLineReq>,
}

pub async fn create_material_transfer(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateTransferReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_inventory, "库存与调拨")?;
    if req.from_warehouse_id == req.to_warehouse_id {
        return Err(AppError::BadRequest("调出仓库与调入仓库不能相同".into()));
    }
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一条调拨明细".into()));
    }
    for line in &req.lines {
        if line.qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("调拨数量必须大于 0".into()));
        }
    }

    let mut tx = state.db.begin().await?;
    let transfer_no = docno::next_no(&mut tx, "MT").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO material_transfers
         (transfer_no, from_warehouse_id, to_warehouse_id, remark, created_by)
         VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(&transfer_no)
    .bind(req.from_warehouse_id)
    .bind(req.to_warehouse_id)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for line in &req.lines {
        sqlx::query("INSERT INTO material_transfer_lines (transfer_id, material_id, qty) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(line.material_id)
            .bind(line.qty)
            .execute(&mut *tx)
            .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "material_transfer",
        Some(&id.to_string()),
        json!({ "transfer_no": transfer_no }),
    )
    .await?;
    let data = load_transfer_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn post_material_transfer(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_inventory, "库存与调拨")?;
    let mut tx = state.db.begin().await?;

    let head = sqlx::query(
        "SELECT status, from_warehouse_id, to_warehouse_id FROM material_transfers WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("调拨单不存在".into()))?;
    let status: String = head.get("status");
    let from_warehouse_id: Uuid = head.get("from_warehouse_id");
    let to_warehouse_id: Uuid = head.get("to_warehouse_id");
    if status != "DRAFT" {
        return Err(AppError::Conflict("仅草稿调拨单可过账".into()));
    }

    let lines = sqlx::query("SELECT material_id, qty FROM material_transfer_lines WHERE transfer_id = $1")
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;

    for line in &lines {
        let material_id: Uuid = line.get("material_id");
        let qty: Decimal = line.get("qty");
        crate::modules::inventory::apply_material_stock(
            &mut tx,
            material_id,
            from_warehouse_id,
            -qty,
            "MATERIAL_TRANSFER",
            Some(id),
            Some(user.account_id),
            None,
        )
        .await?;
        crate::modules::inventory::apply_material_stock(
            &mut tx,
            material_id,
            to_warehouse_id,
            qty,
            "MATERIAL_TRANSFER",
            Some(id),
            Some(user.account_id),
            None,
        )
        .await?;
    }

    sqlx::query("UPDATE material_transfers SET status = 'POSTED', posted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(&mut tx, Some(user.account_id), "POST", "material_transfer", Some(&id.to_string()), json!({})).await?;
    let data = load_transfer_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn cancel_material_transfer(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_inventory, "库存与调拨")?;
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query("UPDATE material_transfers SET status = 'CANCELLED' WHERE id = $1 AND status = 'DRAFT'")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的调拨单可取消".into()));
    }
    audit::record(&mut tx, Some(user.account_id), "CANCEL", "material_transfer", Some(&id.to_string()), json!({})).await?;
    let data = load_transfer_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/material-stocks", get(list_material_stocks))
        .route("/material-txns", get(list_material_txns))
        .route("/material-transfers", get(list_material_transfers).post(create_material_transfer))
        .route("/material-transfers/:id", get(get_material_transfer))
        .route("/material-transfers/:id/post", post(post_material_transfer))
        .route("/material-transfers/:id/cancel", post(cancel_material_transfer))
}
