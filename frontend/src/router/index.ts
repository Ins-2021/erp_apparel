import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router'
import { getToken } from '@/api/http'
import { useAuthStore } from '@/stores/auth'

const routes: RouteRecordRaw[] = [
  { path: '/login', name: 'login', component: () => import('@/views/Login.vue'), meta: { public: true } },
  {
    path: '/change-password',
    name: 'change-password',
    component: () => import('@/views/ChangePassword.vue'),
    meta: { public: true },
  },
  {
    path: '/worker',
    name: 'worker',
    component: () => import('@/views/worker/WorkerReport.vue'),
  },
  {
    path: '/',
    component: () => import('@/layouts/MainLayout.vue'),
    redirect: '/dashboard',
    children: [
      { path: 'dashboard', name: 'dashboard', component: () => import('@/views/Dashboard.vue'), meta: { title: '工作台' } },

      { path: 'masterdata', name: 'masterdata', component: () => import('@/views/masterdata/MasterData.vue'), meta: { title: '基础资料', perm: 'manage_masterdata' } },

      { path: 'production-orders', name: 'production-orders', component: () => import('@/views/production/ProductionOrders.vue'), meta: { title: '生产单', perm: 'manage_production' } },
      { path: 'production-orders/:id', name: 'production-order-detail', component: () => import('@/views/production/ProductionOrderDetail.vue'), meta: { title: '生产单详情', perm: 'manage_production', hidden: true } },
      { path: 'cutting-tasks', name: 'cutting-tasks', component: () => import('@/views/cutting/CuttingTasks.vue'), meta: { title: '裁床登记', perm: 'manage_cutting' } },
      { path: 'work-reports', name: 'work-reports', component: () => import('@/views/reporting/WorkReports.vue'), meta: { title: '报工与审核', perm: 'review_report' } },
      { path: 'rework-tasks', name: 'rework-tasks', component: () => import('@/views/reporting/ReworkTasks.vue'), meta: { title: '返工任务', perm: 'review_report' } },
      { path: 'outsource-orders', name: 'outsource-orders', component: () => import('@/views/outsource/OutsourceOrders.vue'), meta: { title: '外协加工', perm: 'manage_outsource' } },

      { path: 'piece-rates', name: 'piece-rates', component: () => import('@/views/wages/PieceRates.vue'), meta: { title: '计件单价', perm: 'manage_piece_rate' } },
      { path: 'wage-settlements', name: 'wage-settlements', component: () => import('@/views/wages/WageSettlements.vue'), meta: { title: '工资结算', perm: 'manage_wage_settlement' } },
      { path: 'wage-settlements/:id', name: 'wage-settlement-detail', component: () => import('@/views/wages/WageSettlementDetail.vue'), meta: { title: '结算详情', perm: 'manage_wage_settlement', hidden: true } },

      { path: 'material-stocks', name: 'material-stocks', component: () => import('@/views/inventory/MaterialStocks.vue'), meta: { title: '材料库存', perm: 'manage_inventory' } },
      { path: 'material-transfers', name: 'material-transfers', component: () => import('@/views/inventory/MaterialTransfers.vue'), meta: { title: '材料调拨', perm: 'manage_inventory' } },
      { path: 'material-txns', name: 'material-txns', component: () => import('@/views/inventory/MaterialTxns.vue'), meta: { title: '材料流水', perm: 'manage_inventory' } },
      { path: 'finished-stocks', name: 'finished-stocks', component: () => import('@/views/finished/FinishedStocks.vue'), meta: { title: '成品库存', perm: 'manage_finished' } },
      { path: 'finished-inbounds', name: 'finished-inbounds', component: () => import('@/views/finished/FinishedInbounds.vue'), meta: { title: '成品入库', perm: 'manage_finished' } },
      { path: 'finished-txns', name: 'finished-txns', component: () => import('@/views/finished/FinishedTxns.vue'), meta: { title: '成品流水', perm: 'manage_finished' } },

      { path: 'purchase-orders', name: 'purchase-orders', component: () => import('@/views/purchase/PurchaseOrders.vue'), meta: { title: '采购单', perm: 'manage_purchase' } },
      { path: 'purchase-orders/:id', name: 'purchase-order-detail', component: () => import('@/views/purchase/PurchaseOrderDetail.vue'), meta: { title: '采购单详情', perm: 'manage_purchase', hidden: true } },
      { path: 'purchase-receipts', name: 'purchase-receipts', component: () => import('@/views/purchase/PurchaseReceipts.vue'), meta: { title: '采购收货', perm: 'manage_purchase' } },
      { path: 'purchase-reversals', name: 'purchase-reversals', component: () => import('@/views/purchase/PurchaseReversals.vue'), meta: { title: '采购冲销', perm: 'manage_purchase' } },

      { path: 'sales-orders', name: 'sales-orders', component: () => import('@/views/sales/SalesOrders.vue'), meta: { title: '销售单', perm: 'manage_sales' } },
      { path: 'sales-orders/:id', name: 'sales-order-detail', component: () => import('@/views/sales/SalesOrderDetail.vue'), meta: { title: '销售单详情', perm: 'manage_sales', hidden: true } },
      { path: 'allocations', name: 'allocations', component: () => import('@/views/sales/Allocations.vue'), meta: { title: '配货单', perm: 'manage_sales' } },
      { path: 'shipments', name: 'shipments', component: () => import('@/views/sales/Shipments.vue'), meta: { title: '发货单', perm: 'manage_sales' } },
      { path: 'fulfillment-board', name: 'fulfillment-board', component: () => import('@/views/sales/FulfillmentBoard.vue'), meta: { title: '履约看板', perm: 'manage_sales' } },
      { path: 'returns', name: 'returns', component: () => import('@/views/returns/Returns.vue'), meta: { title: '退货单', perm: 'manage_return' } },
      { path: 'exchanges', name: 'exchanges', component: () => import('@/views/returns/Exchanges.vue'), meta: { title: '换货单', perm: 'manage_return' } },

      { path: 'finance-summary', name: 'finance-summary', component: () => import('@/views/finance/FinanceSummary.vue'), meta: { title: '财务总览', perm: 'manage_finance' } },
      { path: 'receivables', name: 'receivables', component: () => import('@/views/finance/Receivables.vue'), meta: { title: '应收管理', perm: 'manage_finance' } },
      { path: 'payables', name: 'payables', component: () => import('@/views/finance/Payables.vue'), meta: { title: '应付管理', perm: 'confirm_finance' } },
      { path: 'receipts-payments', name: 'receipts-payments', component: () => import('@/views/finance/ReceiptsPayments.vue'), meta: { title: '收付款', perm: 'manage_finance' } },
      { path: 'expenses', name: 'expenses', component: () => import('@/views/finance/Expenses.vue'), meta: { title: '费用管理', perm: 'manage_finance' } },

      { path: 'accounts', name: 'accounts', component: () => import('@/views/account/Accounts.vue'), meta: { title: '账号管理', perm: 'manage_account' } },
      { path: 'roles', name: 'roles', component: () => import('@/views/account/Roles.vue'), meta: { title: '角色权限', perm: 'manage_account' } },
    ],
  },
  { path: '/:pathMatch(.*)*', redirect: '/dashboard' },
]

const router = createRouter({
  history: createWebHashHistory(),
  routes,
})

router.beforeEach(async (to) => {
  const auth = useAuthStore()
  const isPublic = !!to.meta.public

  if (!getToken()) {
    if (isPublic) return true
    return { name: 'login' }
  }

  // 已登录：确保用户信息已加载
  if (!auth.loaded) {
    try {
      await auth.fetchMe()
    } catch {
      return { name: 'login' }
    }
  }

  if (auth.user?.must_change_password && to.name !== 'change-password') {
    return { name: 'change-password' }
  }

  if (to.name === 'login') {
    return auth.isWorker ? { name: 'worker' } : { name: 'dashboard' }
  }

  const perm = to.meta.perm as string | undefined
  if (perm && !auth.has(perm) && !auth.has('view_all_data')) {
    // 无权限则回到工作台
    if (to.name !== 'dashboard' && to.name !== 'worker') {
      return { name: auth.isWorker ? 'worker' : 'dashboard' }
    }
  }

  return true
})

export default router
