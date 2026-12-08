use serde::Serialize;

/// 21 项权限，角色权限取并集
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Permissions {
    /// 基础资料管理
    pub manage_masterdata: bool,
    /// 账号与角色管理
    pub manage_account: bool,
    /// 生产单管理
    pub manage_production: bool,
    /// 裁床登记
    pub manage_cutting: bool,
    /// 提交报工
    pub submit_report: bool,
    /// 审核报工
    pub review_report: bool,
    /// 计件单价管理
    pub manage_piece_rate: bool,
    /// 工资结算
    pub manage_wage_settlement: bool,
    /// 库存与调拨
    pub manage_inventory: bool,
    /// 采购与收货
    pub manage_purchase: bool,
    /// 外协加工
    pub manage_outsource: bool,
    /// 成品入库
    pub manage_finished: bool,
    /// 销售/配货/发货
    pub manage_sales: bool,
    /// 退货换货
    pub manage_return: bool,
    /// 财务基础
    pub manage_finance: bool,
    /// 应收应付确认
    pub confirm_finance: bool,
    /// 查看全部数据范围
    pub view_all_data: bool,
    /// 查看本组数据范围
    pub view_group_data: bool,
    /// 审计日志查看
    pub view_audit: bool,
    /// 查看本人报工
    pub view_self_report: bool,
    /// 看板
    pub view_dashboard: bool,
}

impl Permissions {
    pub fn all() -> Self {
        Self {
            manage_masterdata: true,
            manage_account: true,
            manage_production: true,
            manage_cutting: true,
            submit_report: true,
            review_report: true,
            manage_piece_rate: true,
            manage_wage_settlement: true,
            manage_inventory: true,
            manage_purchase: true,
            manage_outsource: true,
            manage_finished: true,
            manage_sales: true,
            manage_return: true,
            manage_finance: true,
            confirm_finance: true,
            view_all_data: true,
            view_group_data: true,
            view_audit: true,
            view_self_report: true,
            view_dashboard: true,
        }
    }

    pub fn for_role(code: &str) -> Self {
        let mut p = Self::default();
        match code {
            "ADMIN" => p = Self::all(),
            "PROD_MANAGER" => {
                p.manage_production = true;
                p.manage_cutting = true;
                p.review_report = true;
                p.manage_piece_rate = true;
                p.manage_inventory = true;
                p.manage_purchase = true;
                p.manage_outsource = true;
                p.manage_finished = true;
                p.manage_sales = true;
                p.manage_return = true;
                p.view_all_data = true;
                p.view_self_report = true;
                p.view_dashboard = true;
            }
            "TEAM_LEADER" => {
                p.manage_cutting = true;
                p.review_report = true;
                p.view_group_data = true;
                p.view_self_report = true;
                p.view_dashboard = true;
            }
            "WORKER" => {
                p.submit_report = true;
                p.view_self_report = true;
            }
            "FINANCE" => {
                p.manage_finance = true;
                p.confirm_finance = true;
                p.manage_wage_settlement = true;
                p.view_all_data = true;
                p.view_audit = true;
                p.view_dashboard = true;
            }
            _ => {}
        }
        p
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            manage_masterdata: self.manage_masterdata || other.manage_masterdata,
            manage_account: self.manage_account || other.manage_account,
            manage_production: self.manage_production || other.manage_production,
            manage_cutting: self.manage_cutting || other.manage_cutting,
            submit_report: self.submit_report || other.submit_report,
            review_report: self.review_report || other.review_report,
            manage_piece_rate: self.manage_piece_rate || other.manage_piece_rate,
            manage_wage_settlement: self.manage_wage_settlement || other.manage_wage_settlement,
            manage_inventory: self.manage_inventory || other.manage_inventory,
            manage_purchase: self.manage_purchase || other.manage_purchase,
            manage_outsource: self.manage_outsource || other.manage_outsource,
            manage_finished: self.manage_finished || other.manage_finished,
            manage_sales: self.manage_sales || other.manage_sales,
            manage_return: self.manage_return || other.manage_return,
            manage_finance: self.manage_finance || other.manage_finance,
            confirm_finance: self.confirm_finance || other.confirm_finance,
            view_all_data: self.view_all_data || other.view_all_data,
            view_group_data: self.view_group_data || other.view_group_data,
            view_audit: self.view_audit || other.view_audit,
            view_self_report: self.view_self_report || other.view_self_report,
            view_dashboard: self.view_dashboard || other.view_dashboard,
        }
    }

    pub fn from_roles(roles: &[String]) -> Self {
        roles
            .iter()
            .fold(Self::default(), |acc, r| acc.union(Self::for_role(r)))
    }

    /// 返回为 true 的权限键名列表
    pub fn keys(&self) -> Vec<String> {
        let v = serde_json::to_value(self).unwrap_or(serde_json::Value::Null);
        let mut keys: Vec<String> = v
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(_, val)| val.as_bool().unwrap_or(false))
                    .map(|(k, _)| k.clone())
                    .collect()
            })
            .unwrap_or_default();
        keys.sort();
        keys
    }

    pub fn require(&self, ok: bool, what: &str) -> Result<(), crate::error::AppError> {
        if ok {
            Ok(())
        } else {
            Err(crate::error::AppError::Forbidden(format!("缺少权限：{what}")))
        }
    }
}

/// 任一权限满足即可
pub fn require_any(flags: &[bool], what: &str) -> Result<(), crate::error::AppError> {
    if flags.iter().any(|f| *f) {
        Ok(())
    } else {
        Err(crate::error::AppError::Forbidden(format!("缺少权限：{what}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_role_equals_all_permissions() {
        assert_eq!(
            Permissions::for_role("ADMIN").keys().len(),
            Permissions::all().keys().len()
        );
    }

    #[test]
    fn worker_role_is_limited() {
        let p = Permissions::for_role("WORKER");
        assert!(p.submit_report);
        assert!(p.view_self_report);
        assert!(!p.manage_production);
        assert!(!p.view_all_data);
        assert_eq!(
            p.keys(),
            vec!["submit_report".to_string(), "view_self_report".to_string()]
        );
    }

    #[test]
    fn team_leader_sees_group_data_not_all() {
        let p = Permissions::for_role("TEAM_LEADER");
        assert!(p.view_group_data);
        assert!(!p.view_all_data);
        assert!(p.review_report);
    }

    #[test]
    fn from_roles_unions_permissions() {
        let roles = vec!["WORKER".to_string(), "FINANCE".to_string()];
        let p = Permissions::from_roles(&roles);
        assert!(p.submit_report); // 来自 WORKER
        assert!(p.confirm_finance); // 来自 FINANCE
        assert!(p.view_all_data); // 来自 FINANCE
    }

    #[test]
    fn unknown_role_grants_nothing() {
        assert!(Permissions::from_roles(&["NOPE".to_string()]).keys().is_empty());
    }

    #[test]
    fn require_helpers() {
        assert!(require_any(&[false, true], "x").is_ok());
        assert!(require_any(&[false, false], "x").is_err());
        assert!(Permissions::default().require(false, "x").is_err());
        assert!(Permissions::all().require(true, "x").is_ok());
    }
}

