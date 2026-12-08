use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub redis_url: String,
    pub jwt_secret: String,
    pub jwt_ttl_minutes: i64,
    pub bind_addr: String,
    pub cors_origins: Vec<String>,
    pub db_max_connections: u32,
    pub admin_username: String,
    pub admin_password: String,
}

fn get(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

impl Config {
    pub fn from_env() -> Self {
        let cors_origins = get("CORS_ORIGINS", "*")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        Self {
            database_url: get(
                "DATABASE_URL",
                "postgres://erp:erp_password@localhost:5432/apparel_erp",
            ),
            redis_url: get("REDIS_URL", "redis://localhost:6379"),
            jwt_secret: get("JWT_SECRET", "dev-secret-change-me"),
            jwt_ttl_minutes: get("JWT_TTL_MINUTES", "720").parse().unwrap_or(720),
            bind_addr: get("APP_BIND_ADDR", "0.0.0.0:8080"),
            cors_origins,
            db_max_connections: get("DB_MAX_CONNECTIONS", "10").parse().unwrap_or(10),
            admin_username: get("ADMIN_USERNAME", "admin"),
            admin_password: get("ADMIN_PASSWORD", "admin12345"),
        }
    }
}
