use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::audit;
use crate::auth::{hash_password, CurrentUser};
use crate::error::{AppError, AppResult};
use crate::pagination::{Page, PageQuery};
use crate::state::AppState;

#[derive(Deserialize)]
pub struct AccountQuery {
    page: Option<i64>,
    page_size: Option<i64>,
    keyword: Option<String>,
}

impl AccountQuery {
    fn pq(&self) -> PageQuery {
        PageQuery {
            page: self.page,
            page_size: self.page_size,
            keyword: self.keyword.clone(),
        }
    }
}

pub async fn list_roles(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_account, "账号管理")?;
    let rows = sqlx::query("SELECT code, name FROM roles ORDER BY code")
        .fetch_all(&state.db)
        .await?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| json!({ "code": r.get::<String, _>("code"), "name": r.get::<String, _>("name") }))
        .collect();
    Ok(Json(json!(items)))
}

pub async fn list_accounts(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(q): Query<AccountQuery>,
) -> AppResult<Json<Page<Value>>> {
    user.permissions.require(user.permissions.manage_account, "账号管理")?;
    let pq = q.pq();
    let kw = pq.keyword_like();

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM accounts a
         WHERE ($1::text IS NULL OR a.username ILIKE $1 OR a.display_name ILIKE $1)",
    )
    .bind(&kw)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query(
        "SELECT jsonb_build_object(
            'id', a.id, 'username', a.username, 'display_name', a.display_name,
            'is_active', a.is_active, 'must_change_password', a.must_change_password,
            'created_at', a.created_at,
            'roles', COALESCE((SELECT jsonb_agg(ar.role_code ORDER BY ar.role_code)
                               FROM account_roles ar WHERE ar.account_id = a.id), '[]'::jsonb)
         ) AS data
         FROM accounts a
         WHERE ($1::text IS NULL OR a.username ILIKE $1 OR a.display_name ILIKE $1)
         ORDER BY a.created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(&kw)
    .bind(pq.page_size())
    .bind((pq.page() - 1) * pq.page_size())
    .fetch_all(&state.db)
    .await?;

    let items = rows.iter().map(|r| r.get::<Value, _>("data")).collect();
    Ok(Json(Page::new(items, total, &pq)))
}

#[derive(Deserialize)]
pub struct CreateAccountReq {
    pub username: String,
    pub password: String,
    pub display_name: String,
    #[serde(default)]
    pub roles: Vec<String>,
}

pub async fn create_account(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateAccountReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_account, "账号管理")?;
    let username = req.username.trim().to_string();
    if username.len() < 3 {
        return Err(AppError::BadRequest("用户名至少 3 个字符".into()));
    }
    if req.display_name.trim().is_empty() {
        return Err(AppError::BadRequest("显示名称不能为空".into()));
    }
    crate::auth::validate_new_password(&req.password)?;
    if req.roles.is_empty() {
        return Err(AppError::BadRequest("至少指定一个角色".into()));
    }
    let hash = hash_password(&req.password)?;

    let mut tx = state.db.begin().await?;
    let acc_id: Uuid = sqlx::query_scalar(
        "INSERT INTO accounts (username, password_hash, display_name, must_change_password)
         VALUES ($1, $2, $3, TRUE) RETURNING id",
    )
    .bind(&username)
    .bind(&hash)
    .bind(req.display_name.trim())
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("用户名已存在".into())
        }
        _ => AppError::from(e),
    })?;

    for role in &req.roles {
        sqlx::query(
            "INSERT INTO account_roles (account_id, role_code) VALUES ($1, $2)
             ON CONFLICT DO NOTHING",
        )
        .bind(acc_id)
        .bind(role)
        .execute(&mut *tx)
        .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id),
        "CREATE",
        "account",
        Some(&acc_id.to_string()),
        json!({ "username": username, "roles": req.roles }),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(json!({ "id": acc_id, "username": username })))
}

#[derive(Deserialize)]
pub struct UpdateAccountReq {
    pub display_name: Option<String>,
    pub is_active: Option<bool>,
    pub roles: Option<Vec<String>>,
}

async fn active_admin_count(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> AppResult<i64> {
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account_roles ar JOIN accounts a ON a.id = ar.account_id
         WHERE ar.role_code = 'ADMIN' AND a.is_active",
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(n)
}

pub async fn update_account(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAccountReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_account, "账号管理")?;

    let mut tx = state.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(8801)")
        .execute(&mut *tx)
        .await?;

    let (is_active,): (bool,) = sqlx::query_as("SELECT is_active FROM accounts WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("账号不存在".into()))?;

    // 判断是否会把最后一个启用管理员移除
    let is_admin: bool = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM account_roles WHERE account_id = $1 AND role_code = 'ADMIN'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?
        > 0;

    let will_deactivate = req.is_active == Some(false) && is_active;
    let will_remove_admin = req
        .roles
        .as_ref()
        .map(|r| !r.iter().any(|x| x == "ADMIN"))
        .unwrap_or(false);

    if (will_deactivate || will_remove_admin) && is_admin {
        let n = active_admin_count(&mut tx).await?;
        if n <= 1 {
            return Err(AppError::Conflict("系统须保留至少一名启用状态的管理员".into()));
        }
    }

    if let Some(name) = &req.display_name {
        sqlx::query("UPDATE accounts SET display_name = $1, updated_at = now() WHERE id = $2")
            .bind(name.trim())
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(active) = req.is_active {
        sqlx::query("UPDATE accounts SET is_active = $1, updated_at = now() WHERE id = $2")
            .bind(active)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(roles) = &req.roles {
        sqlx::query("DELETE FROM account_roles WHERE account_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for r in roles {
            sqlx::query(
                "INSERT INTO account_roles (account_id, role_code) VALUES ($1, $2)
                 ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .bind(r)
            .execute(&mut *tx)
            .await?;
        }
    }
    sqlx::query("UPDATE accounts SET version = version + 1 WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(user.account_id),
        "UPDATE",
        "account",
        Some(&id.to_string()),
        json!({ "display_name": req.display_name, "is_active": req.is_active, "roles": req.roles }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ResetPasswordReq {
    pub new_password: String,
}

pub async fn reset_password(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ResetPasswordReq>,
) -> AppResult<Json<Value>> {
    user.permissions.require(user.permissions.manage_account, "账号管理")?;
    crate::auth::validate_new_password(&req.new_password)?;
    let hash = hash_password(&req.new_password)?;

    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE accounts SET password_hash = $1, must_change_password = TRUE,
         updated_at = now(), version = version + 1 WHERE id = $2",
    )
    .bind(&hash)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(AppError::NotFound("账号不存在".into()));
    }
    audit::record(
        &mut tx,
        Some(user.account_id),
        "RESET_PASSWORD",
        "account",
        Some(&id.to_string()),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/roles", get(list_roles))
        .route("/accounts", get(list_accounts).post(create_account))
        .route("/accounts/:id", patch(update_account))
        .route("/accounts/:id/reset-password", post(reset_password))
}
