use chrono::{DateTime, FixedOffset, TimeZone, Utc};

use crate::error::{AppError, AppResult};

/// 北京时间固定偏移 UTC+8
pub fn offset() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).expect("valid offset")
}

pub fn now() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&offset())
}

/// 解析 "YYYY-MM"，返回 [月初 00:00, 次月初 00:00) 的北京时间区间
pub fn month_range(month: &str) -> AppResult<(DateTime<FixedOffset>, DateTime<FixedOffset>)> {
    let parts: Vec<&str> = month.split('-').collect();
    if parts.len() != 2 {
        return Err(AppError::BadRequest("月份格式应为 YYYY-MM".into()));
    }
    let year: i32 = parts[0]
        .parse()
        .map_err(|_| AppError::BadRequest("月份格式应为 YYYY-MM".into()))?;
    let mon: u32 = parts[1]
        .parse()
        .map_err(|_| AppError::BadRequest("月份格式应为 YYYY-MM".into()))?;
    if !(1..=12).contains(&mon) {
        return Err(AppError::BadRequest("月份取值非法".into()));
    }
    let start = offset()
        .with_ymd_and_hms(year, mon, 1, 0, 0, 0)
        .single()
        .ok_or_else(|| AppError::BadRequest("月份取值非法".into()))?;
    let (ny, nm) = if mon == 12 { (year + 1, 1) } else { (year, mon + 1) };
    let end = offset()
        .with_ymd_and_hms(ny, nm, 1, 0, 0, 0)
        .single()
        .ok_or_else(|| AppError::BadRequest("月份取值非法".into()))?;
    Ok((start, end))
}

/// 当前北京时间所在自然月 "YYYY-MM"
pub fn current_month() -> String {
    now().format("%Y-%m").to_string()
}
