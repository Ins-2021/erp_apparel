use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

use redis::aio::ConnectionManager;

use crate::config::Config;

pub async fn connect(config: &Config) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .connect(&config.database_url)
        .await?;
    Ok(pool)
}

pub async fn connect_redis(url: &str) -> anyhow::Result<ConnectionManager> {
    let client = redis::Client::open(url.to_string())?;
    let manager = client.get_connection_manager().await?;
    Ok(manager)
}
