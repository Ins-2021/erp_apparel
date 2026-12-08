export interface NavItem {
  title: string
  route: string
  perm?: string
  icon?: string
}
export interface NavGroup {
  title: string
  icon: string
  items: NavItem[]
}

// 侧边栏菜单结构（按权限过滤显示）
export const NAV: NavGroup[] = [
  {
    title: '生产管理',
    icon: 'Operation',
    items: [
      { title: '生产单', route: 'production-orders', perm: 'manage_production', icon: 'Document' },
      { title: '裁床登记', route: 'cutting-tasks', perm: 'manage_cutting', icon: 'Scissors' },
      { title: '报工与审核', route: 'work-reports', perm: 'review_report', icon: 'Checked' },
      { title: '返工任务', route: 'rework-tasks', perm: 'review_report', icon: 'RefreshLeft' },
      { title: '外协加工', route: 'outsource-orders', perm: 'manage_outsource', icon: 'Van' },
    ],
  },
  {
    title: '工资结算',
    icon: 'Money',
    items: [
      { title: '计件单价', route: 'piece-rates', perm: 'manage_piece_rate', icon: 'PriceTag' },
      { title: '工资结算', route: 'wage-settlements', perm: 'manage_wage_settlement', icon: 'Wallet' },
    ],
  },
  {
    title: '仓储管理',
    icon: 'Box',
    items: [
      { title: '材料库存', route: 'material-stocks', perm: 'manage_inventory', icon: 'Files' },
      { title: '材料调拨', route: 'material-transfers', perm: 'manage_inventory', icon: 'Switch' },
      { title: '材料流水', route: 'material-txns', perm: 'manage_inventory', icon: 'List' },
      { title: '成品库存', route: 'finished-stocks', perm: 'manage_finished', icon: 'Goods' },
      { title: '成品入库', route: 'finished-inbounds', perm: 'manage_finished', icon: 'Download' },
      { title: '成品流水', route: 'finished-txns', perm: 'manage_finished', icon: 'List' },
    ],
  },
  {
    title: '采购管理',
    icon: 'ShoppingCart',
    items: [
      { title: '采购单', route: 'purchase-orders', perm: 'manage_purchase', icon: 'Tickets' },
      { title: '采购收货', route: 'purchase-receipts', perm: 'manage_purchase', icon: 'Box' },
      { title: '采购冲销', route: 'purchase-reversals', perm: 'manage_purchase', icon: 'RefreshRight' },
    ],
  },
  {
    title: '销售管理',
    icon: 'Sell',
    items: [
      { title: '销售单', route: 'sales-orders', perm: 'manage_sales', icon: 'Document' },
      { title: '配货单', route: 'allocations', perm: 'manage_sales', icon: 'Select' },
      { title: '发货单', route: 'shipments', perm: 'manage_sales', icon: 'Van' },
      { title: '履约看板', route: 'fulfillment-board', perm: 'manage_sales', icon: 'DataLine' },
      { title: '退货单', route: 'returns', perm: 'manage_return', icon: 'RefreshLeft' },
      { title: '换货单', route: 'exchanges', perm: 'manage_return', icon: 'Switch' },
    ],
  },
  {
    title: '财务管理',
    icon: 'Coin',
    items: [
      { title: '财务总览', route: 'finance-summary', perm: 'manage_finance', icon: 'PieChart' },
      { title: '应收管理', route: 'receivables', perm: 'manage_finance', icon: 'TrendCharts' },
      { title: '应付管理', route: 'payables', perm: 'confirm_finance', icon: 'Bottom' },
      { title: '收付款', route: 'receipts-payments', perm: 'manage_finance', icon: 'CreditCard' },
      { title: '费用管理', route: 'expenses', perm: 'manage_finance', icon: 'Document' },
    ],
  },
  {
    title: '系统管理',
    icon: 'Setting',
    items: [
      { title: '基础资料', route: 'masterdata', perm: 'manage_masterdata', icon: 'Collection' },
      { title: '账号管理', route: 'accounts', perm: 'manage_account', icon: 'User' },
      { title: '角色权限', route: 'roles', perm: 'manage_account', icon: 'Key' },
    ],
  },
]
