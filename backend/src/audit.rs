use serde_json::Value;
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use crate::error::AppResult;

/// 与业务同事务写入审计日志
pub async fn record(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Option<Uuid>,
    action: &str,
    entity: &str,
    entity_id: Option<&str>,
    detail: Value,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO audit_logs (account_id, action, entity, entity_id, detail)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(account_id)
    .bind(action)
    .bind(entity)
    .bind(entity_id)
    .bind(detail)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// 供无事务场景（如登录）使用
pub async fn record_conn(
    conn: &mut PgConnection,
    account_id: Option<Uuid>,
    action: &str,
    entity: &str,
    entity_id: Option<&str>,
    detail: Value,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO audit_logs (account_id, action, entity, entity_id, detail)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(account_id)
    .bind(action)
    .bind(entity)
    .bind(entity_id)
    .bind(detail)
    .execute(conn)
    .await?;
    Ok(())
}
