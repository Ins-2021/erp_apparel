use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::jwt::issue_token;
use crate::auth::password::{hash_password, validate_new_password, verify_password};
use crate::auth::session::{self, SessionData};
use crate::auth::AuthUser;
use crate::error::{bad_request, conflict, forbidden, not_found, unprocessable, AppError, AppResult};
use crate::paging::Page;
use crate::state::AppState;
use crate::util::gen_no;
use crate::{audit, rbac};

// ---------------------------------------------------------------------------
// 请求 / 响应模型
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub must_change_password: bool,
    pub display_name: String,
    pub roles: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub account_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub must_change_password: bool,
    pub roles: Vec<String>,
    pub groups: Vec<Uuid>,
    pub permissions: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub old_password: String,
    pub new_password: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AccountRow {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub must_change_password: bool,
    pub is_active: bool,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct AccountDetail {
    #[serde(flatten)]
    pub account: AccountRow,
    pub roles: Vec<String>,
    pub groups: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ListAccountsQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateAccountRequest {
    pub username: String,
    pub display_name: String,
    pub initial_password: String,
    #[serde(default)]
    pub roles: Vec<String>,
    #[serde(default)]
    pub groups: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAccountRequest {
    pub display_name: Option<String>,
    pub version: i32,
}

#[derive(Debug, Deserialize)]
pub struct SetStatusRequest {
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetRolesRequest {
    pub roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetGroupsRequest {
    pub groups: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    pub new_password: String,
}

// ---------------------------------------------------------------------------
// 公共辅助
// ---------------------------------------------------------------------------

fn ensure(cond: bool, msg: &str) -> AppResult<()> {
    if cond {
        Ok(())
    } else {
        Err(unprocessable(msg))
    }
}

fn require_account_manage(user: &AuthUser) -> AppResult<()> {
    if user.permissions.account_manage {
        Ok(())
    } else {
        Err(forbidden("无权管理账号"))
    }
}

async fn validate_roles(pool: &sqlx::PgPool, roles: &[String]) -> AppResult<()> {
    if roles.is_empty() {
        return Ok(());
    }
    let known: Vec<String> = sqlx::query_scalar("SELECT code FROM roles")
        .fetch_all(pool)
        .await?;
    for r in roles {
        if !known.contains(r) {
            return Err(bad_request(format!("未知角色: {r}")));
        }
    }
    Ok(())
}

/// 装配会话快照（账号 + 角色 + 组别）
pub async fn load_session_data(pool: &sqlx::PgPool, account_id: Uuid) -> AppResult<Option<SessionData>> {
    let account = sqlx::query_as::<_, (Uuid, String, String, bool, bool)>(
        "SELECT id, username, display_name, must_change_password, is_active FROM accounts WHERE id=$1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await?;
    let Some((id, username, display_name, must_change_password, is_active)) = account else {
        return Ok(None);
    };
    if !is_active {
        return Ok(None);
    }
    let roles: Vec<String> =
        sqlx::query_scalar("SELECT role_code FROM account_roles WHERE account_id=$1 ORDER BY role_code")
            .bind(account_id)
            .fetch_all(pool)
            .await?;
    let groups: Vec<Uuid> =
        sqlx::query_scalar("SELECT group_id FROM account_groups WHERE account_id=$1")
            .bind(account_id)
            .fetch_all(pool)
            .await?;
    Ok(Some(SessionData {
        account_id: id,
        username,
        display_name,
        must_change_password,
        roles,
        groups,
    }))
}

/// 并发安全的“最后一个启用管理员”保护。
async fn guard_last_admin(tx: &mut sqlx::PgConnection, exclude: Uuid) -> AppResult<()> {
    // 串行化管理员相关变更
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(8801_i64)
        .execute(&mut *tx)
        .await?;
    let remaining: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM accounts a
         JOIN account_roles ar ON ar.account_id = a.id
         WHERE ar.role_code = 'ADMIN' AND a.is_active AND a.id <> $1",
    )
    .bind(exclude)
    .fetch_one(&mut *tx)
    .await?;
    if remaining == 0 {
        return Err(conflict("系统必须至少保留一个启用的管理员"));
    }
    Ok(())
}

async fn fetch_account_detail(pool: &sqlx::PgPool, id: Uuid) -> AppResult<AccountDetail> {
    let account = sqlx::query_as::<_, AccountRow>(
        "SELECT id, username, display_name, must_change_password, is_active, version, created_at, updated_at
         FROM accounts WHERE id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| not_found("账号不存在"))?;
    let roles: Vec<String> =
        sqlx::query_scalar("SELECT role_code FROM account_roles WHERE account_id=$1 ORDER BY role_code")
            .bind(id)
            .fetch_all(pool)
            .await?;
    let groups: Vec<Uuid> = sqlx::query_scalar("SELECT group_id FROM account_groups WHERE account_id=$1")
        .bind(id)
        .fetch_all(pool)
        .await?;
    Ok(AccountDetail { account, roles, groups })
}

fn permission_names(p: &rbac::Permissions) -> Vec<String> {
    let mut v = Vec::new();
    macro_rules! push {
        ($($f:ident),*) => { $( if p.$f { v.push(stringify!($f).to_string()); } )* };
    }
    push!(
        account_manage, masterdata_write, production_read_all, production_read_group, production_write,
        cutting_read, cutting_write, report_self, report_leader, report_review, rework_write,
        wage_read, wage_manage, inventory_write, purchase_write, outsource_write, finished_write,
        sales_write, returns_write, finance_read, finance_write
    );
    v
}

// ---------------------------------------------------------------------------
// 认证相关
// ---------------------------------------------------------------------------

pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> AppResult<Json<LoginResponse>> {
    let row = sqlx::query_as::<_, (Uuid, String, String, bool)>(
        "SELECT id, display_name, password_hash, is_active FROM accounts WHERE username=$1",
    )
    .bind(req.username.trim())
    .fetch_optional(&state.db)
    .await?;

    let Some((id, display_name, password_hash, is_active)) = row else {
        return Err(AppError::Unauthorized("用户名或密码错误".into()));
    };
    if !verify_password(&req.password, &password_hash) {
        return Err(AppError::Unauthorized("用户名或密码错误".into()));
    }
    if !is_active {
        return Err(forbidden("账号已停用"));
    }

    let data = load_session_data(&state.db, id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("账号不可用".into()))?;

    let sid = Uuid::new_v4().to_string();
    let mut conn = state.redis.clone();
    session::save_session(&mut conn, &sid, &data, state.config.jwt_ttl.as_secs()).await?;

    let token = issue_token(
        &state.config.jwt_secret,
        &id.to_string(),
        &sid,
        state.config.jwt_ttl,
    )?;

    Ok(Json(LoginResponse {
        token,
        must_change_password: data.must_change_password,
        display_name,
        roles: data.roles,
    }))
}

pub async fn logout(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> AppResult<Json<serde_json::Value>> {
    let mut conn = state.redis.clone();
    session::delete_session(&mut conn, &user.sid, user.account_id()).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn me(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> AppResult<Json<MeResponse>> {
    // 以数据库为准刷新一次（防止会话载荷过期）
    if let Some(data) = load_session_data(&state.db, user.account_id()).await? {
        let mut conn = state.redis.clone();
        session::save_session(&mut conn, &user.sid, &data, state.config.jwt_ttl.as_secs()).await?;
        let permissions = data.permissions();
        return Ok(Json(MeResponse {
            account_id: data.account_id,
            username: data.username.clone(),
            display_name: data.display_name.clone(),
            must_change_password: data.must_change_password,
            roles: data.roles,
            groups: data.groups,
            permissions: permission_names(&permissions),
        }));
    }
    Err(AppError::Unauthorized("账号不可用".into()))
}

pub async fn change_password(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<ChangePasswordRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id=$1")
        .bind(user.account_id())
        .fetch_one(&state.db)
        .await?;
    if !verify_password(&req.old_password, &hash) {
        return Err(unprocessable("原密码不正确"));
    }
    validate_new_password(&req.new_password, if user.session.must_change_password { None } else { Some(&req.old_password) })?;

    let new_hash = hash_password(&req.new_password)?;
    let mut tx = state.db.begin().await?;

    sqlx::query("UPDATE accounts SET password_hash=$1, must_change_password=FALSE, version=version+1, updated_at=now() WHERE id=$2")
        .bind(&new_hash)
        .bind(user.account_id())
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(user.account_id()),
        user.display_name(),
        "CHANGE_PASSWORD",
        "account",
        Some(user.account_id().to_string()),
        None,
        None,
        None,
    )
    .await?;
    tx.commit().await?;

    // 使其他会话失效，并保留当前会话（载荷更新为已改密）
    let mut conn = state.redis.clone();
    session::delete_all_sessions(&mut conn, user.account_id()).await?;
    if let Some(mut data) = load_session_data(&state.db, user.account_id()).await? {
        data.must_change_password = false;
        session::save_session(&mut conn, &user.sid, &data, state.config.jwt_ttl.as_secs()).await?;
    }

    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------------------------------------------------------------------------
// 账号管理（管理员）
// ---------------------------------------------------------------------------

pub async fn list_accounts(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Query(q): Query<ListAccountsQuery>,
) -> AppResult<Json<Page<AccountDetail>>> {
    require_account_manage(&user)?;
    let (page, page_size) = (q.page.unwrap_or(1).max(1), q.page_size.unwrap_or(20).clamp(1, 200));
    let offset = (page - 1) * page_size;
    let keyword = q.keyword.map(|k| format!("%{}%", k.trim()));

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM accounts
         WHERE ($1::text IS NULL OR username ILIKE $1 OR display_name ILIKE $1)
           AND ($2::bool IS NULL OR is_active = $2)",
    )
    .bind(keyword.as_deref())
    .bind(q.is_active)
    .fetch_one(&state.db)
    .await?;

    let rows = sqlx::query_as::<_, AccountRow>(
        "SELECT id, username, display_name, must_change_password, is_active, version, created_at, updated_at
         FROM accounts
         WHERE ($1::text IS NULL OR username ILIKE $1 OR display_name ILIKE $1)
           AND ($2::bool IS NULL OR is_active = $2)
         ORDER BY created_at DESC, id
         LIMIT $3 OFFSET $4",
    )
    .bind(keyword.as_deref())
    .bind(q.is_active)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let roles: Vec<String> =
            sqlx::query_scalar("SELECT role_code FROM account_roles WHERE account_id=$1 ORDER BY role_code")
                .bind(row.id)
                .fetch_all(&state.db)
                .await?;
        let groups: Vec<Uuid> = sqlx::query_scalar("SELECT group_id FROM account_groups WHERE account_id=$1")
            .bind(row.id)
            .fetch_all(&state.db)
            .await?;
        items.push(AccountDetail { account: row, roles, groups });
    }

    Ok(Json(Page::new(items, total, page, page_size)))
}

pub async fn get_account(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<AccountDetail>> {
    require_account_manage(&user)?;
    Ok(Json(fetch_account_detail(&state.db, id).await?))
}

pub async fn create_account(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Json(req): Json<CreateAccountRequest>,
) -> AppResult<Json<AccountDetail>> {
    require_account_manage(&user)?;
    let username = req.username.trim().to_string();
    ensure(!username.is_empty(), "用户名不能为空")?;
    ensure(!req.display_name.trim().is_empty(), "显示名称不能为空")?;
    validate_new_password(&req.initial_password, None)?;
    validate_roles(&state.db, &req.roles).await?;

    let hash = hash_password(&req.initial_password)?;
    let mut tx = state.db.begin().await?;

    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE username=$1)")
        .bind(&username)
        .fetch_one(&mut *tx)
        .await?;
    if exists {
        return Err(conflict("用户名已存在"));
    }

    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO accounts (id, username, display_name, password_hash, must_change_password)
         VALUES ($1,$2,$3,$4,TRUE)",
    )
    .bind(id)
    .bind(&username)
    .bind(req.display_name.trim())
    .bind(&hash)
    .execute(&mut *tx)
    .await?;

    for r in &req.roles {
        sqlx::query("INSERT INTO account_roles (account_id, role_code) VALUES ($1,$2)")
            .bind(id)
            .bind(r)
            .execute(&mut *tx)
            .await?;
    }
    for g in &req.groups {
        sqlx::query("INSERT INTO account_groups (account_id, group_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(g)
            .execute(&mut *tx)
            .await?;
    }

    audit::record(
        &mut tx,
        Some(user.account_id()),
        user.display_name(),
        "CREATE_ACCOUNT",
        "account",
        Some(id.to_string()),
        None,
        Some(serde_json::json!({ "username": username, "roles": req.roles })),
        Some(serde_json::json!({ "req_no": gen_no("AUD") })),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(fetch_account_detail(&state.db, id).await?))
}

pub async fn update_account(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAccountRequest>,
) -> AppResult<Json<AccountDetail>> {
    require_account_manage(&user)?;
    let name = req.display_name.map(|s| s.trim().to_string());
    if let Some(n) = &name {
        ensure(!n.is_empty(), "显示名称不能为空")?;
    }
    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE accounts SET display_name = COALESCE($1, display_name), version = version + 1, updated_at = now()
         WHERE id=$2 AND version=$3",
    )
    .bind(name.as_deref())
    .bind(id)
    .bind(req.version)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(conflict("数据已被他人修改，请刷新后重试"));
    }
    audit::record(
        &mut tx,
        Some(user.account_id()),
        user.display_name(),
        "UPDATE_ACCOUNT",
        "account",
        Some(id.to_string()),
        None,
        Some(serde_json::json!({ "display_name": name })),
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(fetch_account_detail(&state.db, id).await?))
}

pub async fn set_account_status(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<SetStatusRequest>,
) -> AppResult<Json<AccountDetail>> {
    require_account_manage(&user)?;
    let mut tx = state.db.begin().await?;

    if !req.is_active {
        guard_last_admin(&mut tx, id).await?;
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accounts WHERE id=$1)")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Err(not_found("账号不存在"));
    }
    sqlx::query("UPDATE accounts SET is_active=$1, version=version+1, updated_at=now() WHERE id=$2")
        .bind(req.is_active)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(user.account_id()),
        user.display_name(),
        "SET_ACCOUNT_STATUS",
        "account",
        Some(id.to_string()),
        None,
        Some(serde_json::json!({ "is_active": req.is_active })),
        None,
    )
    .await?;
    tx.commit().await?;

    if !req.is_active {
        let mut conn = state.redis.clone();
        session::delete_all_sessions(&mut conn, id).await?;
    }
    Ok(Json(fetch_account_detail(&state.db, id).await?))
}

pub async fn set_account_roles(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<SetRolesRequest>,
) -> AppResult<Json<AccountDetail>> {
    require_account_manage(&user)?;
    validate_roles(&state.db, &req.roles).await?;

    let mut tx = state.db.begin().await?;
    guard_last_admin(&mut tx, id).await?;

    sqlx::query("DELETE FROM account_roles WHERE account_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for r in &req.roles {
        sqlx::query("INSERT INTO account_roles (account_id, role_code) VALUES ($1,$2)")
            .bind(id)
            .bind(r)
            .execute(&mut *tx)
            .await?;
    }
    audit::record(
        &mut tx,
        Some(user.account_id()),
        user.display_name(),
        "SET_ACCOUNT_ROLES",
        "account",
        Some(id.to_string()),
        None,
        Some(serde_json::json!({ "roles": req.roles })),
        None,
    )
    .await?;
    tx.commit().await?;

    refresh_online_sessions(&state, id, req.roles).await?;
    Ok(Json(fetch_account_detail(&state.db, id).await?))
}

pub async fn set_account_groups(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<SetGroupsRequest>,
) -> AppResult<Json<AccountDetail>> {
    require_account_manage(&user)?;
    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM account_groups WHERE account_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for g in &req.groups {
        sqlx::query("INSERT INTO account_groups (account_id, group_id) VALUES ($1,$2)")
            .bind(id)
            .bind(g)
            .execute(&mut *tx)
            .await?;
    }
    audit::record(
        &mut tx,
        Some(user.account_id()),
        user.display_name(),
        "SET_ACCOUNT_GROUPS",
        "account",
        Some(id.to_string()),
        None,
        Some(serde_json::json!({ "groups": req.groups })),
        None,
    )
    .await?;
    tx.commit().await?;

    let roles: Vec<String> = sqlx::query_scalar("SELECT role_code FROM account_roles WHERE account_id=$1")
        .bind(id)
        .fetch_all(&state.db)
        .await?;
    refresh_online_sessions(&state, id, roles).await?;
    Ok(Json(fetch_account_detail(&state.db, id).await?))
}

pub async fn reset_password(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<Uuid>,
    Json(req): Json<ResetPasswordRequest>,
) -> AppResult<Json<serde_json::Value>> {
    require_account_manage(&user)?;
    validate_new_password(&req.new_password, None)?;
    let hash = hash_password(&req.new_password)?;

    let mut tx = state.db.begin().await?;
    let affected = sqlx::query(
        "UPDATE accounts SET password_hash=$1, must_change_password=TRUE, version=version+1, updated_at=now() WHERE id=$2",
    )
    .bind(&hash)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if affected == 0 {
        return Err(not_found("账号不存在"));
    }
    audit::record(
        &mut tx,
        Some(user.account_id()),
        user.display_name(),
        "RESET_PASSWORD",
        "account",
        Some(id.to_string()),
        None,
        None,
        None,
    )
    .await?;
    tx.commit().await?;

    let mut conn = state.redis.clone();
    session::delete_all_sessions(&mut conn, id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// 角色/组别变更后刷新在线会话，使权限即时生效。
async fn refresh_online_sessions(state: &AppState, account_id: Uuid, _roles: Vec<String>) -> AppResult<()> {
    if let Some(data) = load_session_data(&state.db, account_id).await? {
        let mut conn = state.redis.clone();
        session::refresh_sessions(&mut conn, account_id, &data, state.config.jwt_ttl.as_secs()).await?;
    } else {
        // 账号已停用或不存在：直接清除会话
        let mut conn = state.redis.clone();
        session::delete_all_sessions(&mut conn, account_id).await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn public_router() -> Router<AppState> {
    Router::new().route("/auth/login", post(login))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/auth/change-password", post(change_password))
        .route("/accounts", get(list_accounts).post(create_account))
        .route("/accounts/:id", get(get_account).patch(update_account))
        .route("/accounts/:id/status", post(set_account_status))
        .route("/accounts/:id/roles", post(set_account_roles))
        .route("/accounts/:id/groups", post(set_account_groups))
        .route("/accounts/:id/reset-password", post(reset_password))
        .route("/roles", get(list_roles))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RoleRow {
    pub code: String,
    pub name: String,
    pub description: String,
}

pub async fn list_roles(
    State(state): State<AppState>,
    Extension(_user): Extension<AuthUser>,
) -> AppResult<Json<Vec<RoleRow>>> {
    let rows = sqlx::query_as::<_, RoleRow>("SELECT code, name, description FROM roles ORDER BY code")
        .fetch_all(&state.db)
        .await?;
    Ok(Json(rows))
}
