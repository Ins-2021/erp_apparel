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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_is_utc_plus_8() {
        assert_eq!(offset().local_minus_utc(), 8 * 3600);
    }

    #[test]
    fn month_range_mid_year() {
        let (start, end) = month_range("2026-02").unwrap();
        assert_eq!(start.format("%Y-%m-%d %H:%M").to_string(), "2026-02-01 00:00");
        assert_eq!(end.format("%Y-%m-%d %H:%M").to_string(), "2026-03-01 00:00");
    }

    #[test]
    fn month_range_december_rolls_to_next_year() {
        let (start, end) = month_range("2026-12").unwrap();
        assert_eq!(start.format("%Y-%m-%d").to_string(), "2026-12-01");
        assert_eq!(end.format("%Y-%m-%d").to_string(), "2027-01-01");
    }

    #[test]
    fn month_range_rejects_bad_input() {
        assert!(month_range("2026").is_err());
        assert!(month_range("2026-13").is_err());
        assert!(month_range("2026-00").is_err());
        assert!(month_range("abcd-01").is_err());
        assert!(month_range("2026-ab").is_err());
    }
}
