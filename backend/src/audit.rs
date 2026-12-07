use serde_json::Value;
use uuid::Uuid;

/// 审计记录写入（与业务事务同一事务提交）。失败会使整个事务回滚。
#[allow(clippy::too_many_arguments)]
pub async fn record(
    conn: &mut sqlx::PgConnection,
    actor_id: Option<Uuid>,
    actor_name: &str,
    action: &str,
    entity_type: &str,
    entity_id: Option<String>,
    before: Option<Value>,
    after: Option<Value>,
    detail: Option<Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"INSERT INTO audit_logs
           (actor_id, actor_name, action, entity_type, entity_id, before_snapshot, after_snapshot, detail)
           VALUES ($1,$2,$3,$4,$5,$6,$7,$8)"#,
    )
    .bind(actor_id)
    .bind(actor_name)
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(before)
    .bind(after)
    .bind(detail)
    .execute(conn)
    .await?;
    Ok(())
}
