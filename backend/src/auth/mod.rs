mod current_user;
mod jwt;
pub mod middleware;
mod password;

pub use current_user::CurrentUser;
pub use password::{hash_password, validate_new_password, verify_password};

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::audit;
use crate::error::{AppError, AppResult};
use crate::permissions::Permissions;
use crate::state::AppState;
use crate::timeutil;

#[derive(Deserialize)]
pub struct LoginReq {
    pub username: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResp {
    pub token: String,
    pub must_change_password: bool,
    pub display_name: String,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginReq>,
) -> AppResult<Json<LoginResp>> {
    let row = sqlx::query_as::<_, (Uuid, String, String, bool, bool)>(
        "SELECT id, password_hash, display_name, is_active, must_change_password
         FROM accounts WHERE username = $1",
    )
    .bind(req.username.trim())
    .fetch_optional(&state.db)
    .await?;

    let (id, hash, display_name, is_active, must_change) =
        row.ok_or_else(|| AppError::Unauthorized("用户名或密码错误".into()))?;

    if !is_active || !password::verify_password(&req.password, &hash) {
        return Err(AppError::Unauthorized("用户名或密码错误".into()));
    }

    let roles: Vec<String> =
        sqlx::query_scalar("SELECT role_code FROM account_roles WHERE account_id = $1")
            .bind(id)
            .fetch_all(&state.db)
            .await?;
    let permissions = Permissions::from_roles(&roles);

    let jti = Uuid::new_v4().to_string();
    let now = timeutil::now();
    let exp = now.timestamp() + state.config.jwt_ttl_minutes * 60;
    let claims = jwt::Claims {
        sub: id.to_string(),
        username: req.username.clone(),
        jti: jti.clone(),
        iat: now.timestamp(),
        exp,
    };
    let token = jwt::encode_token(&state.config.jwt_secret, &claims)?;

    let mut conn = state.redis.clone();
    let ttl = (state.config.jwt_ttl_minutes * 60) as u64;
    let _: () = conn
        .set_ex(format!("sess:{jti}"), id.to_string(), ttl)
        .await?;

    let mut c = state.db.acquire().await?;
    let _ = audit::record_conn(
        &mut c,
        Some(id),
        "LOGIN",
        "account",
        Some(&id.to_string()),
        json!({ "username": req.username }),
    )
    .await;

    Ok(Json(LoginResp {
        token,
        must_change_password: must_change,
        display_name,
        roles,
        permissions: permissions.keys(),
    }))
}

pub async fn logout(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<serde_json::Value>> {
    let mut conn = state.redis.clone();
    let _: () = conn.del(format!("sess:{}", user.jti)).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn me(user: CurrentUser) -> AppResult<Json<serde_json::Value>> {
    Ok(Json(json!({
        "account_id": user.account_id,
        "username": user.username,
        "display_name": user.display_name,
        "roles": user.roles,
        "permissions": user.permissions.keys(),
        "employee_id": user.employee_id,
        "must_change_password": user.must_change_password,
    })))
}

#[derive(Deserialize)]
pub struct ChangePasswordReq {
    pub old_password: String,
    pub new_password: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<ChangePasswordReq>,
) -> AppResult<Json<serde_json::Value>> {
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
        .bind(user.account_id)
        .fetch_one(&state.db)
        .await?;
    if !password::verify_password(&req.old_password, &hash) {
        return Err(AppError::BadRequest("原密码错误".into()));
    }
    password::validate_new_password(&req.new_password)?;
    if req.new_password == req.old_password {
        return Err(AppError::BadRequest("新密码不能与原密码相同".into()));
    }
    let new_hash = password::hash_password(&req.new_password)?;

    let mut tx = state.db.begin().await?;
    sqlx::query(
        "UPDATE accounts SET password_hash = $1, must_change_password = FALSE,
         updated_at = now(), version = version + 1 WHERE id = $2",
    )
    .bind(&new_hash)
    .bind(user.account_id)
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut tx,
        Some(user.account_id),
        "CHANGE_PASSWORD",
        "account",
        Some(&user.account_id.to_string()),
        json!({}),
    )
    .await?;
    tx.commit().await?;

    Ok(Json(json!({ "ok": true })))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/auth/change-password", post(change_password))
}
