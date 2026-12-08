use sqlx::PgConnection;

use crate::error::AppResult;
use crate::timeutil;

/// 按 前缀+年月 生成连续单号，例如 PO2026120001
pub async fn next_no(conn: &mut PgConnection, prefix: &str) -> AppResult<String> {
    let period = timeutil::now().format("%Y%m").to_string();
    let last: i64 = sqlx::query_scalar(
        "INSERT INTO doc_sequences (prefix, period, last_no) VALUES ($1, $2, 1)
         ON CONFLICT (prefix, period) DO UPDATE SET last_no = doc_sequences.last_no + 1
         RETURNING last_no",
    )
    .bind(prefix)
    .bind(&period)
    .fetch_one(conn)
    .await?;
    Ok(format!("{prefix}{period}{last:04}"))
}
