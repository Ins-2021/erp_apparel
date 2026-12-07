use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppResult;

pub const SESSION_PREFIX: &str = "erp:sess:";
pub const USER_SESSIONS_PREFIX: &str = "erp:user_sessions:";

/// 会话快照。鉴权时直接读取本结构，避免每次请求都查库。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionData {
    pub account_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub must_change_password: bool,
    pub roles: Vec<String>,
    pub groups: Vec<Uuid>,
}

impl SessionData {
    pub fn permissions(&self) -> crate::rbac::Permissions {
        crate::rbac::Permissions::from_roles(&self.roles)
    }
}

fn sess_key(sid: &str) -> String {
    format!("{SESSION_PREFIX}{sid}")
}
fn user_key(account_id: Uuid) -> String {
    format!("{USER_SESSIONS_PREFIX}{account_id}")
}

pub async fn save_session(
    conn: &mut ConnectionManager,
    sid: &str,
    data: &SessionData,
    ttl_secs: u64,
) -> AppResult<()> {
    let payload = serde_json::to_string(data).map_err(|e| crate::error::internal(e.to_string()))?;
    let _: () = conn.set_ex(sess_key(sid), payload, ttl_secs).await?;
    let _: () = conn.sadd(user_key(data.account_id), sid).await?;
    let _: () = conn.expire(user_key(data.account_id), ttl_secs as i64).await?;
    Ok(())
}

pub async fn load_session(conn: &mut ConnectionManager, sid: &str) -> AppResult<Option<SessionData>> {
    let raw: Option<String> = conn.get(sess_key(sid)).await?;
    match raw {
        Some(s) => Ok(serde_json::from_str(&s).ok()),
        None => Ok(None),
    }
}

pub async fn delete_session(conn: &mut ConnectionManager, sid: &str, account_id: Uuid) -> AppResult<()> {
    let _: () = conn.del(sess_key(sid)).await?;
    let _: () = conn.srem(user_key(account_id), sid).await?;
    Ok(())
}

/// 使账号的全部会话失效（停用账号、重置密码时使用）。
pub async fn delete_all_sessions(conn: &mut ConnectionManager, account_id: Uuid) -> AppResult<()> {
    let sids: Vec<String> = conn.smembers(user_key(account_id)).await?;
    for sid in sids {
        let _: () = conn.del(sess_key(&sid)).await?;
    }
    let _: () = conn.del(user_key(account_id)).await?;
    Ok(())
}

/// 角色/组别变更后刷新在线会话载荷（不强制重新登录）。
pub async fn refresh_sessions(
    conn: &mut ConnectionManager,
    account_id: Uuid,
    data: &SessionData,
    ttl_secs: u64,
) -> AppResult<()> {
    let sids: Vec<String> = conn.smembers(user_key(account_id)).await?;
    let payload = serde_json::to_string(data).map_err(|e| crate::error::internal(e.to_string()))?;
    for sid in sids {
        let _: () = conn.set_ex(sess_key(&sid), &payload, ttl_secs).await?;
    }
    Ok(())
}
