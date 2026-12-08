use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use redis::AsyncCommands;
use uuid::Uuid;

use super::current_user::CurrentUser;
use super::jwt;
use crate::error::AppError;
use crate::permissions::Permissions;
use crate::state::AppState;

fn strip_api(path: &str) -> &str {
    path.strip_prefix("/api").unwrap_or(path)
}

/// 无需登录即可访问
pub fn is_public(path: &str) -> bool {
    matches!(strip_api(path), "/auth/login" | "/health")
}

/// 首次改密前仍允许访问的接口
fn allowed_before_password_change(path: &str) -> bool {
    matches!(
        strip_api(path),
        "/auth/me" | "/auth/change-password" | "/auth/logout" | "/health"
    )
}

pub async fn auth_middleware(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let path = req.uri().path().to_string();
    if is_public(&path) {
        return Ok(next.run(req).await);
    }

    let token = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.trim().to_string())
        .ok_or_else(|| AppError::Unauthorized("缺少访问令牌".into()))?;

    let claims = jwt::decode_token(&state.config.jwt_secret, &token)?;
    let account_id: Uuid = claims
        .sub
        .parse()
        .map_err(|_| AppError::Unauthorized("令牌无效".into()))?;

    let mut conn = state.redis.clone();
    let exists: i64 = conn.exists(format!("sess:{}", claims.jti)).await?;
    if exists == 0 {
        return Err(AppError::Unauthorized("登录已失效，请重新登录".into()));
    }

    let row = sqlx::query_as::<_, (Uuid, String, String, bool, bool)>(
        "SELECT id, username, display_name, is_active, must_change_password FROM accounts WHERE id = $1",
    )
    .bind(account_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::Unauthorized("账号不存在".into()))?;
    let (id, username, display_name, is_active, must_change_password) = row;
    if !is_active {
        return Err(AppError::Unauthorized("账号已停用".into()));
    }

    let roles: Vec<String> =
        sqlx::query_scalar("SELECT role_code FROM account_roles WHERE account_id = $1")
            .bind(account_id)
            .fetch_all(&state.db)
            .await?;
    let permissions = Permissions::from_roles(&roles);

    let emp = sqlx::query_as::<_, (Uuid, Option<Uuid>)>(
        "SELECT id, group_id FROM employees WHERE account_id = $1 AND is_active LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(&state.db)
    .await?;
    let employee_id = emp.as_ref().map(|r| r.0);
    let mut group_ids: Vec<Uuid> = emp.as_ref().and_then(|r| r.1).into_iter().collect();
    if let Some(eid) = employee_id {
        let led: Vec<Uuid> =
            sqlx::query_scalar("SELECT group_id FROM group_leaders WHERE employee_id = $1")
                .bind(eid)
                .fetch_all(&state.db)
                .await?;
        for g in led {
            if !group_ids.contains(&g) {
                group_ids.push(g);
            }
        }
    }

    if must_change_password && !allowed_before_password_change(&path) {
        return Err(AppError::Forbidden("首次登录需先修改密码".into()));
    }

    let user = CurrentUser {
        account_id: id,
        username,
        display_name,
        roles,
        permissions,
        employee_id,
        group_ids,
        must_change_password,
        jti: claims.jti,
    };
    req.extensions_mut().insert(user);
    Ok(next.run(req).await)
}
