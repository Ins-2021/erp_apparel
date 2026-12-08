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
use crate::modules::finished::apply_finished_stock;
use crate::pagination::{Page, PageQuery};
use crate::permissions::require_any;
use crate::state::AppState;

const RT_SELECT: &str = "jsonb_build_object(
    'id', r.id, 'return_no', r.return_no,
    'sales_order_id', r.sales_order_id, 'order_no', so.order_no,
    'customer_id', r.customer_id, 'customer_name', c.name,
    'warehouse_id', r.warehouse_id, 'warehouse_name', w.name,
    'kind', r.kind, 'status', r.status, 'remark', r.remark,
    'created_at', r.created_at, 'posted_at', r.posted_at
)";

const RT_LINES: &str = "jsonb_build_object('lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
    'id', l.id, 'style_id', l.style_id, 'style_no', st.style_no, 'style_name', st.name,
    'color_name', col.name, 'size_name', sz.name,
    'qty', l.qty::text, 'unit_price', l.unit_price::text, 'disposition', l.disposition)
    ORDER BY st.style_no, col.name, sz.sort_order)
    FROM sales_return_lines l
    JOIN styles st ON st.id = l.style_id
    JOIN colors col ON col.id = l.color_id
    JOIN sizes sz ON sz.id = l.size_id
    WHERE l.return_id = r.id), '[]'::jsonb))";

fn rt_from() -> &'static str {
    "FROM sales_returns r
     JOIN customers c ON c.id = r.customer_id
     JOIN warehouses w ON w.id = r.warehouse_id
     LEFT JOIN sales_orders so ON so.id = r.sales_order_id"
}

async fn load_return_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let row = sqlx::query(&format!(
        "SELECT ({}) || {} AS data {} WHERE r.id = $1",
        RT_SELECT,
        RT_LINES,
        rt_from()
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::NotFound("退货单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

#[derive(Deserialize)]
pub struct ReturnQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
    kind: Option<String>,
    status: Option<String>,
}

pub async fn list_returns(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReturnQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_return,
            user.permissions.view_all_data,
            user.permissions.manage_sales,
        ],
        "查看退货单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR r.return_no ILIKE $1 OR c.name ILIKE $1)
            AND ($2::text IS NULL OR r.kind = $2)
            AND ($3::text IS NULL OR r.status = $3)",
        rt_from()
    ))
    .bind(&kw)
    .bind(&q.kind)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR r.return_no ILIKE $1 OR c.name ILIKE $1)
            AND ($2::text IS NULL OR r.kind = $2)
            AND ($3::text IS NULL OR r.status = $3)
         ORDER BY r.created_at DESC LIMIT $4 OFFSET $5",
        RT_SELECT,
        rt_from()
    ))
    .bind(&kw)
    .bind(&q.kind)
    .bind(&q.status)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

pub async fn get_return(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    require_any(
        &[
            user.permissions.manage_return,
            user.permissions.view_all_data,
            user.permissions.manage_sales,
        ],
        "查看退货单",
    )?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(load_return_json(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct ReturnLineReq {
    pub style_id: Uuid,
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub qty: Decimal,
    pub unit_price: Decimal,
    pub disposition: String,
}

#[derive(Deserialize)]
pub struct CreateReturnReq {
    pub sales_order_id: Option<Uuid>,
    pub customer_id: Uuid,
    pub warehouse_id: Uuid,
    pub kind: String,
    pub remark: Option<String>,
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub lines: Vec<ReturnLineReq>,
}

pub async fn create_return(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateReturnReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_return, "退货管理")?;
    if req.kind != "RETURN" && req.kind != "EXCHANGE" {
        return Err(AppError::BadRequest("退货类型非法".into()));
    }
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一行退货明细".into()));
    }
    for l in &req.lines {
        if l.qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("退货数量必须大于 0".into()));
        }
        if l.disposition != "RESTOCK" && l.disposition != "SCRAP" {
            return Err(AppError::BadRequest("处理方式非法".into()));
        }
    }

    let mut tx = state.db.begin().await?;

    // 幂等：同一提交人 + 幂等键，直接返回既有单据
    if let Some(key) = req.idempotency_key.as_deref() {
        if !key.trim().is_empty() {
            if let Some(existing_id) = sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM sales_returns WHERE created_by = $1 AND idempotency_key = $2",
            )
            .bind(user.account_id)
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?
            {
                let data = load_return_json(&mut tx, existing_id).await?;
                tx.commit().await?;
                return Ok(Json(data));
            }
        }
    }

    let return_no = docno::next_no(&mut tx, "RT").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO sales_returns
         (return_no, sales_order_id, customer_id, warehouse_id, kind, remark, idempotency_key, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(&return_no)
    .bind(req.sales_order_id)
    .bind(req.customer_id)
    .bind(req.warehouse_id)
    .bind(&req.kind)
    .bind(&req.remark)
    .bind(req.idempotency_key.as_deref())
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for l in &req.lines {
        sqlx::query(
            "INSERT INTO sales_return_lines
             (return_id, style_id, color_id, size_id, qty, unit_price, disposition)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(l.style_id)
        .bind(l.color_id)
        .bind(l.size_id)
        .bind(l.qty)
        .bind(l.unit_price)
        .bind(&l.disposition)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "sales_return",
        Some(&id.to_string()),
        json!({ "return_no": return_no, "kind": req.kind }),
    )
    .await?;
    let data = load_return_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn post_return(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_return, "退货过账")?;
    let mut tx = state.db.begin().await?;

    let row = sqlx::query_as::<_, (String, Uuid, Uuid)>(
        "SELECT status, customer_id, warehouse_id FROM sales_returns WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("退货单不存在".into()))?;
    let (status, customer_id, warehouse_id) = row;
    if status != "DRAFT" {
        return Err(AppError::Conflict("仅草稿状态的退货单可过账".into()));
    }

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Decimal, Decimal, String)>(
        "SELECT style_id, color_id, size_id, qty, unit_price, disposition
         FROM sales_return_lines WHERE return_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    if lines.is_empty() {
        return Err(AppError::BadRequest("退货单没有明细".into()));
    }

    let mut amount_total = Decimal::ZERO;
    for (style_id, color_id, size_id, qty, unit_price, disposition) in &lines {
        if disposition == "RESTOCK" {
            apply_finished_stock(
                &mut *tx,
                *style_id,
                *color_id,
                *size_id,
                warehouse_id,
                *qty,
                "SALES_RETURN",
                Some(id),
                Some(user.account_id),
                None,
            )
            .await?;
        }
        amount_total += *qty * *unit_price;
    }

    // 红冲应收：金额取负值，直接核销
    if amount_total > Decimal::ZERO {
        let ar_no = docno::next_no(&mut tx, "AR").await?;
        let reversal = -amount_total;
        sqlx::query(
            "INSERT INTO receivables
             (doc_no, customer_id, source_type, source_id, amount, settled_amount, status, created_by)
             VALUES ($1,$2,'SALES_RETURN',$3,$4,$4,'SETTLED',$5)",
        )
        .bind(&ar_no)
        .bind(customer_id)
        .bind(id)
        .bind(reversal)
        .bind(user.account_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE sales_returns SET status = 'POSTED', posted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "POST",
        "sales_return",
        Some(&id.to_string()),
        json!({ "amount": amount_total.to_string() }),
    )
    .await?;
    let data = load_return_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn cancel_return(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_return, "退货管理")?;
    let mut tx = state.db.begin().await?;
    let affected =
        sqlx::query("UPDATE sales_returns SET status = 'CANCELLED' WHERE id = $1 AND status = 'DRAFT'")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的退货单可作废".into()));
    }
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CANCEL",
        "sales_return",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_return_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

// ============ 换货 ============

const EX_SELECT: &str = "jsonb_build_object(
    'id', e.id, 'exchange_no', e.exchange_no,
    'sales_return_id', e.sales_return_id, 'return_no', r.return_no,
    'customer_id', e.customer_id, 'customer_name', c.name,
    'warehouse_id', e.warehouse_id, 'warehouse_name', w.name,
    'status', e.status, 'remark', e.remark, 'created_at', e.created_at, 'posted_at', e.posted_at
)";

const EX_LINES: &str = "jsonb_build_object('lines', COALESCE((SELECT jsonb_agg(jsonb_build_object(
    'id', l.id, 'style_id', l.style_id, 'style_no', st.style_no, 'style_name', st.name,
    'color_name', col.name, 'size_name', sz.name,
    'qty', l.qty::text, 'unit_price', l.unit_price::text)
    ORDER BY st.style_no, col.name, sz.sort_order)
    FROM exchange_lines l
    JOIN styles st ON st.id = l.style_id
    JOIN colors col ON col.id = l.color_id
    JOIN sizes sz ON sz.id = l.size_id
    WHERE l.exchange_id = e.id), '[]'::jsonb))";

fn ex_from() -> &'static str {
    "FROM exchanges e
     JOIN sales_returns r ON r.id = e.sales_return_id
     JOIN customers c ON c.id = e.customer_id
     JOIN warehouses w ON w.id = e.warehouse_id"
}

async fn load_exchange_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let row = sqlx::query(&format!(
        "SELECT ({}) || {} AS data {} WHERE e.id = $1",
        EX_SELECT,
        EX_LINES,
        ex_from()
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::NotFound("换货单不存在".into()))?;
    Ok(row.get::<Value, _>("data"))
}

pub async fn list_exchanges(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<ReturnQuery>,
) -> AppResult<Json<Page<Value>>> {
    require_any(
        &[
            user.permissions.manage_return,
            user.permissions.view_all_data,
            user.permissions.manage_sales,
        ],
        "查看换货单",
    )?;
    let pq = PageQuery {
        page: q.page,
        page_size: q.page_size,
        keyword: q.keyword.clone(),
    };
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) {} WHERE ($1::text IS NULL OR e.exchange_no ILIKE $1 OR c.name ILIKE $1)
            AND ($2::text IS NULL OR e.status = $2)",
        ex_from()
    ))
    .bind(&kw)
    .bind(&q.status)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(&format!(
        "SELECT {} AS data {} WHERE ($1::text IS NULL OR e.exchange_no ILIKE $1 OR c.name ILIKE $1)
            AND ($2::text IS NULL OR e.status = $2)
         ORDER BY e.created_at DESC LIMIT $3 OFFSET $4",
        EX_SELECT,
        ex_from()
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

#[derive(Deserialize)]
pub struct ExchangeLineReq {
    pub style_id: Uuid,
    pub color_id: Uuid,
    pub size_id: Uuid,
    pub qty: Decimal,
    pub unit_price: Decimal,
}

#[derive(Deserialize)]
pub struct CreateExchangeReq {
    pub sales_return_id: Uuid,
    pub warehouse_id: Uuid,
    pub remark: Option<String>,
    #[serde(default)]
    pub lines: Vec<ExchangeLineReq>,
}

pub async fn create_exchange(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateExchangeReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_return, "换货管理")?;
    if req.lines.is_empty() {
        return Err(AppError::BadRequest("请至少录入一行换货明细".into()));
    }
    for l in &req.lines {
        if l.qty <= Decimal::ZERO {
            return Err(AppError::BadRequest("换货数量必须大于 0".into()));
        }
    }

    let mut tx = state.db.begin().await?;
    let row = sqlx::query_as::<_, (String, Uuid)>(
        "SELECT status, customer_id FROM sales_returns WHERE id = $1",
    )
    .bind(req.sales_return_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("退货单不存在".into()))?;
    let (status, customer_id) = row;
    if status != "POSTED" {
        return Err(AppError::Conflict("仅已过账的退货单可换货".into()));
    }

    let exchange_no = docno::next_no(&mut tx, "EX").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO exchanges (exchange_no, sales_return_id, customer_id, warehouse_id, remark, created_by)
         VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(&exchange_no)
    .bind(req.sales_return_id)
    .bind(customer_id)
    .bind(req.warehouse_id)
    .bind(&req.remark)
    .bind(user.account_id)
    .fetch_one(&mut *tx)
    .await?;

    for l in &req.lines {
        sqlx::query(
            "INSERT INTO exchange_lines (exchange_id, style_id, color_id, size_id, qty, unit_price)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(l.style_id)
        .bind(l.color_id)
        .bind(l.size_id)
        .bind(l.qty)
        .bind(l.unit_price)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "exchange",
        Some(&id.to_string()),
        json!({ "exchange_no": exchange_no }),
    )
    .await?;
    let data = load_exchange_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn post_exchange(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_return, "换货过账")?;
    let mut tx = state.db.begin().await?;

    let row = sqlx::query_as::<_, (String, Uuid)>(
        "SELECT status, warehouse_id FROM exchanges WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("换货单不存在".into()))?;
    let (status, warehouse_id) = row;
    if status != "DRAFT" {
        return Err(AppError::Conflict("仅草稿状态的换货单可过账".into()));
    }

    let lines = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Decimal)>(
        "SELECT style_id, color_id, size_id, qty FROM exchange_lines WHERE exchange_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    if lines.is_empty() {
        return Err(AppError::BadRequest("换货单没有明细".into()));
    }

    for (style_id, color_id, size_id, qty) in &lines {
        apply_finished_stock(
            &mut *tx,
            *style_id,
            *color_id,
            *size_id,
            warehouse_id,
            -*qty,
            "EXCHANGE",
            Some(id),
            Some(user.account_id),
            None,
        )
        .await?;
    }

    sqlx::query("UPDATE exchanges SET status = 'POSTED', posted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "POST",
        "exchange",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_exchange_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub async fn cancel_exchange(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_return, "换货管理")?;
    let mut tx = state.db.begin().await?;
    let affected =
        sqlx::query("UPDATE exchanges SET status = 'CANCELLED' WHERE id = $1 AND status = 'DRAFT'")
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if affected == 0 {
        return Err(AppError::Conflict("仅草稿状态的换货单可作废".into()));
    }
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CANCEL",
        "exchange",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    let data = load_exchange_json(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(data))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/returns", get(list_returns).post(create_return))
        .route("/returns/:id", get(get_return))
        .route("/returns/:id/post", post(post_return))
        .route("/returns/:id/cancel", post(cancel_return))
        .route("/exchanges", get(list_exchanges).post(create_exchange))
        .route("/exchanges/:id/post", post(post_exchange))
        .route("/exchanges/:id/cancel", post(cancel_exchange))
}
