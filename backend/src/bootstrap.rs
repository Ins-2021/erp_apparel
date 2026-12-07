use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::password::hash_password;

/// 保护“系统至少保留一个启用管理员”的咨询锁键，与账号停用/移除角色共用。
const LAST_ADMIN_LOCK: i64 = 8801;

/// 确保系统存在至少一个启用的管理员账号。
///
/// 仅当当前没有任何启用的管理员时才创建，账号信息取自环境变量：
/// - `ADMIN_USERNAME`（默认 `admin`）
/// - `ADMIN_PASSWORD`（默认 `admin12345`，初始密码首次登录后必须修改）
///
/// 并发启动时通过事务级咨询锁串行化，避免重复创建。
pub async fn ensure_admin(db: &PgPool) -> anyhow::Result<()> {
    let existing: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account_roles ar
         JOIN accounts a ON a.id = ar.account_id
         WHERE ar.role_code = 'ADMIN' AND a.is_active",
    )
    .fetch_one(db)
    .await?;
    if existing > 0 {
        return Ok(());
    }

    let username = std::env::var("ADMIN_USERNAME").unwrap_or_else(|_| "admin".to_string());
    let password = std::env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "admin12345".to_string());

    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LAST_ADMIN_LOCK)
        .execute(&mut *tx)
        .await?;

    let again: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account_roles ar
         JOIN accounts a ON a.id = ar.account_id
         WHERE ar.role_code = 'ADMIN' AND a.is_active",
    )
    .fetch_one(&mut *tx)
    .await?;
    if again > 0 {
        tx.rollback().await?;
        return Ok(());
    }

    let hash = hash_password(&password)?;
    let account_id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO accounts (username, display_name, password_hash, must_change_password, is_active)
         VALUES ($1, $2, $3, TRUE, TRUE)
         ON CONFLICT (username) DO NOTHING
         RETURNING id",
    )
    .bind(&username)
    .bind("系统管理员")
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(id) = account_id {
        sqlx::query(
            "INSERT INTO account_roles (account_id, role_code) VALUES ($1, 'ADMIN')
             ON CONFLICT (account_id, role_code) DO NOTHING",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tracing::info!("已创建初始管理员账号: {username}（首次登录需修改初始密码）");
    }

    tx.commit().await?;
    Ok(())
}
