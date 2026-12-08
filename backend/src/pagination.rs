use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
}

impl PageQuery {
    pub fn limit_offset(&self) -> (i64, i64) {
        let page = self.page.unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(20).clamp(1, 200);
        (size, (page - 1) * size)
    }
    pub fn keyword_like(&self) -> Option<String> {
        self.keyword
            .as_ref()
            .map(|k| k.trim())
            .filter(|k| !k.is_empty())
            .map(|k| format!("%{k}%"))
    }
    pub fn page(&self) -> i64 {
        self.page.unwrap_or(1).max(1)
    }
    pub fn page_size(&self) -> i64 {
        self.page_size.unwrap_or(20).clamp(1, 200)
    }
}

#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

impl<T> Page<T> {
    pub fn new(items: Vec<T>, total: i64, q: &PageQuery) -> Self {
        Self {
            items,
            total,
            page: q.page(),
            page_size: q.page_size(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(page: Option<i64>, page_size: Option<i64>, keyword: Option<&str>) -> PageQuery {
        PageQuery {
            page,
            page_size,
            keyword: keyword.map(|s| s.to_string()),
        }
    }

    #[test]
    fn defaults_are_page1_size20() {
        let q = q(None, None, None);
        assert_eq!(q.page(), 1);
        assert_eq!(q.page_size(), 20);
        assert_eq!(q.limit_offset(), (20, 0));
    }

    #[test]
    fn page_and_size_are_clamped() {
        let q = q(Some(0), Some(9999), None);
        assert_eq!(q.page(), 1);
        assert_eq!(q.page_size(), 200);
        assert_eq!(q.limit_offset(), (200, 0));
    }

    #[test]
    fn offset_skips_previous_pages() {
        let q = q(Some(3), Some(10), None);
        assert_eq!(q.limit_offset(), (10, 20));
    }

    #[test]
    fn keyword_like_trims_and_wraps() {
        assert_eq!(q(None, None, Some("  ab ")).keyword_like().as_deref(), Some("%ab%"));
    }

    #[test]
    fn blank_keyword_is_none() {
        assert_eq!(q(None, None, Some("   ")).keyword_like(), None);
        assert_eq!(q(None, None, None).keyword_like(), None);
    }

    #[test]
    fn page_new_carries_metadata() {
        let q = q(Some(2), Some(5), None);
        let p = Page::new(vec![1, 2, 3], 42, &q);
        assert_eq!(p.items, vec![1, 2, 3]);
        assert_eq!(p.total, 42);
        assert_eq!(p.page, 2);
        assert_eq!(p.page_size, 5);
    }
}
