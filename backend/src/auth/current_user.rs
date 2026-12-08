use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use uuid::Uuid;

use crate::error::AppError;
use crate::permissions::Permissions;

/// 经认证中间件注入的当前用户上下文
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub account_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub roles: Vec<String>,
    pub permissions: Permissions,
    pub employee_id: Option<Uuid>,
    /// 员工所属生产组（含本人所在组与所负责的组），由中间件注入，用于组级数据范围过滤
    pub group_ids: Vec<Uuid>,
    pub must_change_password: bool,
    pub jti: String,
}

impl CurrentUser {
    /// 组级数据范围：
    /// - `None`：不受组限制（拥有 `view_all_data`，可见全部数据）
    /// - `Some(ids)`：仅可见这些生产组的数据（空列表表示无可见数据）
    pub fn group_scope(&self) -> Option<Vec<Uuid>> {
        if self.permissions.view_all_data {
            None
        } else if self.permissions.view_group_data {
            Some(self.group_ids.clone())
        } else {
            Some(Vec::new())
        }
    }
}

#[axum::async_trait]
impl<S> FromRequestParts<S> for CurrentUser
where
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CurrentUser>()
            .cloned()
            .ok_or_else(|| AppError::Unauthorized("未认证".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::Permissions;

    fn user(p: Permissions, groups: Vec<Uuid>) -> CurrentUser {
        CurrentUser {
            account_id: Uuid::nil(),
            username: "u".into(),
            display_name: "u".into(),
            roles: vec![],
            permissions: p,
            employee_id: None,
            group_ids: groups,
            must_change_password: false,
            jti: "j".into(),
        }
    }

    #[test]
    fn view_all_data_has_no_group_scope() {
        assert!(user(Permissions::all(), vec![Uuid::new_v4()])
            .group_scope()
            .is_none());
    }

    #[test]
    fn group_scope_limits_to_own_groups() {
        let mut p = Permissions::default();
        p.view_group_data = true;
        let g = Uuid::new_v4();
        assert_eq!(user(p, vec![g]).group_scope(), Some(vec![g]));
    }

    #[test]
    fn without_scope_permission_cannot_see_group_data() {
        // 即便该员工挂在某组下，没有 view_group_data 也不可见
        let p = Permissions::default();
        assert_eq!(user(p, vec![Uuid::new_v4()]).group_scope(), Some(vec![]));
    }
}
