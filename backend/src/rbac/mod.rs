use uuid::Uuid;

/// 固定角色编码
pub mod role {
    pub const ADMIN: &str = "ADMIN";
    pub const PROD_MANAGER: &str = "PROD_MANAGER";
    pub const TEAM_LEADER: &str = "TEAM_LEADER";
    pub const WORKER: &str = "WORKER";
    pub const FINANCE: &str = "FINANCE";
}

/// 合并后的权限集合。一个账号可拥有多个角色，权限取并集。
#[derive(Debug, Clone, Default)]
pub struct Permissions {
    pub account_manage: bool,
    pub masterdata_write: bool,

    pub production_read_all: bool,
    pub production_read_group: bool,
    pub production_write: bool,

    pub cutting_read: bool,
    pub cutting_write: bool,

    pub report_self: bool,
    pub report_leader: bool,
    pub report_review: bool,
    pub rework_write: bool,

    pub wage_read: bool,
    pub wage_manage: bool,

    pub inventory_write: bool,
    pub purchase_write: bool,
    pub outsource_write: bool,
    pub finished_write: bool,

    pub sales_write: bool,
    pub returns_write: bool,

    pub finance_read: bool,
    pub finance_write: bool,
}

impl Permissions {
    pub fn from_roles(roles: &[String]) -> Self {
        let mut p = Permissions::default();
        for r in roles {
            match r.as_str() {
                role::ADMIN => p.apply_admin(),
                role::PROD_MANAGER => p.apply_prod_manager(),
                role::TEAM_LEADER => p.apply_team_leader(),
                role::WORKER => p.apply_worker(),
                role::FINANCE => p.apply_finance(),
                _ => {}
            }
        }
        p
    }

    fn apply_admin(&mut self) {
        self.account_manage = true;
        self.masterdata_write = true;
        self.production_read_all = true;
        self.production_write = true;
        self.cutting_read = true;
        self.cutting_write = true;
        self.report_self = true;
        self.report_leader = true;
        self.report_review = true;
        self.rework_write = true;
        self.wage_read = true;
        self.wage_manage = true;
        self.inventory_write = true;
        self.purchase_write = true;
        self.outsource_write = true;
        self.finished_write = true;
        self.sales_write = true;
        self.returns_write = true;
        self.finance_read = true;
        self.finance_write = true;
    }

    fn apply_prod_manager(&mut self) {
        self.production_read_all = true;
        self.production_write = true;
        self.cutting_read = true;
        self.cutting_write = true;
        self.report_review = true;
        self.rework_write = true;
        self.inventory_write = true;
        self.purchase_write = true;
        self.outsource_write = true;
        self.finished_write = true;
        self.sales_write = true;
        self.returns_write = true;
        // 不因主管角色自动获得工资/财务金额权限
    }

    fn apply_team_leader(&mut self) {
        self.production_read_group = true;
        self.cutting_read = true;
        self.report_leader = true;
        self.rework_write = true;
    }

    fn apply_worker(&mut self) {
        self.report_self = true;
    }

    fn apply_finance(&mut self) {
        self.wage_read = true;
        self.finance_read = true;
        self.finance_write = true;
    }
}

/// 数据范围判定辅助
pub fn has_role(roles: &[String], code: &str) -> bool {
    roles.iter().any(|r| r == code)
}

/// 生产单可见性：全厂 / 授权组别 / 仅自己
pub fn can_view_group(perm: &Permissions, session_groups: &[Uuid], group_id: Option<Uuid>) -> bool {
    if perm.production_read_all {
        return true;
    }
    if perm.production_read_group {
        return match group_id {
            Some(g) => session_groups.contains(&g),
            None => false,
        };
    }
    false
}
