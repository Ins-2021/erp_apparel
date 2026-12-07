use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::Response;

use crate::error::AppError;
use crate::rbac::Permissions;
use crate::state::AppState;

use super::jwt::verify_token;
use super::session::{load_session, SessionData};

/// 通过鉴权中间件注入到请求扩展中的当前登录用户。
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub session: SessionData,
    pub sid: String,
    pub permissions: Permissions,
}

impl AuthUser {
    pub fn account_id(&self) -> uuid::Uuid {
        self.session.account_id
    }
    pub fn display_name(&self) -> &str {
        &self.session.display_name
    }
    pub fn groups(&self) -> &[uuid::Uuid] {
        &self.session.groups
    }
}

fn bearer_token(req: &Request) -> Option<String> {
    req.headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.trim().to_string())
}

/// 首次改密前仅放行这些路径，其余业务接口一律拒绝。
///
/// 注意：路由通过 `nest("/api", ...)` 挂载，中间件内 `uri().path()` 已去掉 `/api` 前缀，
/// 故这里同时兼容带与不带前缀的写法。
fn allowed_before_password_change(path: &str) -> bool {
    let p = path.strip_prefix("/api").unwrap_or(path);
    matches!(p, "/auth/me" | "/auth/change-password" | "/auth/logout" | "/health")
}

pub async fn require_auth(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let token = bearer_token(&req).ok_or_else(|| AppError::Unauthorized("缺少访问令牌".into()))?;
    let claims = verify_token(&state.config.jwt_secret, &token)?;

    let mut conn = state.redis.clone();
    let session = load_session(&mut conn, &claims.sid)
        .await?
        .ok_or_else(|| AppError::Unauthorized("登录状态已失效，请重新登录".into()))?;

    if session.account_id.to_string() != claims.sub {
        return Err(AppError::Unauthorized("登录状态无效".into()));
    }

    if session.must_change_password && !allowed_before_password_change(req.uri().path()) {
        return Err(AppError::PasswordChangeRequired("首次登录需先修改初始密码".into()));
    }

    let permissions = session.permissions();
    req.extensions_mut().insert(AuthUser {
        session,
        sid: claims.sid,
        permissions,
    });

    Ok(next.run(req).await)
}
