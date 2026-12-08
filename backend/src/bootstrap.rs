use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::hash_password;
use crate::config::Config;

/// 确保系统中至少存在一个启用的管理员账号；不存在则按配置创建。
pub async fn ensure_admin(db: &PgPool, config: &Config) -> anyhow::Result<()> {
    let existing: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account_roles ar JOIN accounts a ON a.id = ar.account_id
         WHERE ar.role_code = 'ADMIN' AND a.is_active",
    )
    .fetch_one(db)
    .await?;
    if existing > 0 {
        return Ok(());
    }

    let mut tx = db.begin().await?;
    // 串行化并发启动，避免重复创建
    sqlx::query("SELECT pg_advisory_xact_lock(8801)")
        .execute(&mut *tx)
        .await?;
    let again: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account_roles ar JOIN accounts a ON a.id = ar.account_id
         WHERE ar.role_code = 'ADMIN' AND a.is_active",
    )
    .fetch_one(&mut *tx)
    .await?;

    if again == 0 {
        let hash = hash_password(&config.admin_password).map_err(|e| anyhow::anyhow!("{e}"))?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO accounts (username, password_hash, display_name, must_change_password)
             VALUES ($1, $2, $3, TRUE)
             ON CONFLICT (username) DO NOTHING
             RETURNING id",
        )
        .bind(&config.admin_username)
        .bind(&hash)
        .bind("系统管理员")
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(id) = id {
            sqlx::query(
                "INSERT INTO account_roles (account_id, role_code) VALUES ($1, 'ADMIN')
                 ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tracing::info!("已创建初始管理员账号：{}（首次登录须改密）", config.admin_username);
        }
    }

    tx.commit().await?;
    Ok(())
}
