use std::env;

pub const DEFAULT_JWT_SECRET: &str = "dev-secret-change-me";
pub const DEFAULT_ADMIN_PASSWORD: &str = "admin12345";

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
    /// 运行环境：development（默认）/ production
    pub app_env: String,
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
        let cfg = Self {
            database_url: get(
                "DATABASE_URL",
                "postgres://erp:erp_password@localhost:5432/apparel_erp",
            ),
            redis_url: get("REDIS_URL", "redis://localhost:6379"),
            jwt_secret: get("JWT_SECRET", DEFAULT_JWT_SECRET),
            jwt_ttl_minutes: get("JWT_TTL_MINUTES", "720").parse().unwrap_or(720),
            bind_addr: get("APP_BIND_ADDR", "0.0.0.0:8080"),
            cors_origins,
            db_max_connections: get("DB_MAX_CONNECTIONS", "10").parse().unwrap_or(10),
            admin_username: get("ADMIN_USERNAME", "admin"),
            admin_password: get("ADMIN_PASSWORD", DEFAULT_ADMIN_PASSWORD),
            app_env: get("APP_ENV", "development"),
        };
        cfg.check_security();
        cfg
    }

    pub fn is_production(&self) -> bool {
        self.app_env.eq_ignore_ascii_case("production")
    }

    /// 返回当前安全配置的问题清单（生产环境不允许出现）
    pub fn security_issues(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if self.jwt_secret == DEFAULT_JWT_SECRET {
            issues.push("JWT_SECRET 仍为默认值".to_string());
        }
        if self.admin_password == DEFAULT_ADMIN_PASSWORD {
            issues.push("ADMIN_PASSWORD 仍为默认值".to_string());
        }
        if self.cors_origins.iter().any(|o| o == "*") {
            issues.push("CORS_ORIGINS 为通配符 *".to_string());
        }
        issues
    }

    /// 生产环境强制校验安全配置；开发环境仅告警
    fn check_security(&self) {
        let issues = self.security_issues();
        if issues.is_empty() {
            return;
        }
        if self.is_production() {
            panic!(
                "生产环境(APP_ENV=production)安全配置校验失败：{}。请通过环境变量修正后重启。",
                issues.join("；")
            );
        }
        tracing::warn!(
            "检测到默认/宽松安全配置（{}）；请勿用于生产，生产环境请设置 APP_ENV=production 以强制校验",
            issues.join("；")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Config {
        Config {
            database_url: "postgres://erp:erp@db:5432/apparel_erp".into(),
            redis_url: "redis://redis:6379".into(),
            jwt_secret: "a-strong-random-secret-value".into(),
            jwt_ttl_minutes: 720,
            bind_addr: "0.0.0.0:8080".into(),
            cors_origins: vec!["https://erp.example.com".into()],
            db_max_connections: 10,
            admin_username: "admin".into(),
            admin_password: "a-strong-admin-password".into(),
            app_env: "production".into(),
        }
    }

    #[test]
    fn secure_config_has_no_issues() {
        assert!(base().security_issues().is_empty());
    }

    #[test]
    fn default_values_are_flagged() {
        let mut c = base();
        c.jwt_secret = DEFAULT_JWT_SECRET.into();
        c.admin_password = DEFAULT_ADMIN_PASSWORD.into();
        c.cors_origins = vec!["*".into()];
        assert_eq!(c.security_issues().len(), 3);
    }

    #[test]
    fn wildcard_cors_flagged() {
        let mut c = base();
        c.cors_origins = vec!["https://a.com".into(), "*".into()];
        assert_eq!(c.security_issues(), vec!["CORS_ORIGINS 为通配符 *".to_string()]);
    }

    #[test]
    fn production_detection_is_case_insensitive() {
        let mut c = base();
        c.app_env = "Production".into();
        assert!(c.is_production());
        c.app_env = "development".into();
        assert!(!c.is_production());
    }
}
