use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};

use crate::error::{AppError, AppResult};

/// 密码最少长度
pub const MIN_PASSWORD_LEN: usize = 8;

pub fn hash_password(pw: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("密码哈希失败: {e}")))
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default().verify_password(pw.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

/// 校验新密码是否满足策略（不与当前密码相同）。
pub fn validate_new_password(new_pw: &str, current_pw: Option<&str>) -> AppResult<()> {
    if new_pw.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::Unprocessable(format!(
            "密码至少需要 {MIN_PASSWORD_LEN} 个字符"
        )));
    }
    if let Some(cur) = current_pw {
        if cur == new_pw {
            return Err(AppError::Unprocessable("新密码不得与当前密码相同".into()));
        }
    }
    Ok(())
}
