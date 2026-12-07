use chrono::{DateTime, FixedOffset, NaiveDate, Utc};

/// 统一使用北京时间（东八区）处理业务时间与自然月。
pub fn beijing_offset() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).expect("valid offset")
}

pub fn now_beijing() -> DateTime<FixedOffset> {
    Utc::now().with_timezone(&beijing_offset())
}

/// 北京时间自然月字符串，如 "2026-12"。
pub fn beijing_month(dt: DateTime<FixedOffset>) -> String {
    dt.format("%Y-%m").to_string()
}

/// 判断某北京时间自然月是否已经结束（相对当前时间）。
pub fn month_has_ended(month: &str) -> bool {
    let current = beijing_month(now_beijing());
    month < current.as_str()
}

pub fn parse_month_start(month: &str) -> Option<DateTime<FixedOffset>> {
    let naive = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()?;
    let dt = naive.and_hms_opt(0, 0, 0)?;
    Some(dt.and_local_timezone(beijing_offset()).single()?)
}

/// 颜色判重键：去除首尾空白，并去掉末尾一个“色”字。
pub fn color_name_key(name: &str) -> String {
    let trimmed = name.trim();
    if let Some(stripped) = trimmed.strip_suffix('色') {
        stripped.to_string()
    } else {
        trimmed.to_string()
    }
}

/// 生成带前缀的业务单号：PREFIX-YYYYMMDD-XXXXXXXX
pub fn gen_no(prefix: &str) -> String {
    use rand::Rng;
    let suffix: String = {
        let mut rng = rand::thread_rng();
        (0..8)
            .map(|_| {
                let n = rng.gen_range(0..36);
                std::char::from_digit(n, 36).unwrap_or('0')
            })
            .collect::<String>()
            .to_uppercase()
    };
    format!("{prefix}-{}-{}", now_beijing().format("%Y%m%d"), suffix)
}

/// 生成随机报工码（服务端签发）。
pub fn gen_report_code() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..12)
        .map(|_| {
            let n = rng.gen_range(0..36);
            std::char::from_digit(n, 36).unwrap_or('0')
        })
        .collect::<String>()
        .to_uppercase()
}

/// 校验中国大陆手机号：以 1 开头的 11 位数字。
pub fn is_valid_employee_no(no: &str) -> bool {
    no.len() == 11 && no.starts_with('1') && no.chars().all(|c| c.is_ascii_digit())
}

/// 请求体哈希，用于幂等记录比对。
pub fn request_hash(body: &serde_json::Value) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    body.to_string().hash(&mut hasher);
    format!("{:x}", hasher.finish())
}
