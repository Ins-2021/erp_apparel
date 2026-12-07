import { createRouter, createWebHistory, type RouteRecordRaw } from 'vue-router'
import { getToken } from '@/api/http'
import { useAuthStore } from '@/store/auth'

const routes: RouteRecordRaw[] = [
  { path: '/login', name: 'login', component: () => import('@/views/Login.vue'), meta: { public: true } },
  {
    path: '/change-password',
    name: 'change-password',
    component: () => import('@/views/ChangePassword.vue'),
  },
  // 工人手机端报工（PWA，独立于管理后台布局）
  {
    path: '/m/report',
    name: 'worker-report',
    component: () => import('@/views/worker/WorkerReport.vue'),
    meta: { perm: 'report_self' },
  },
  {
    path: '/',
    component: () => import('@/layouts/MainLayout.vue'),
    redirect: '/dashboard',
    children: [
      { path: 'dashboard', name: 'dashboard', component: () => import('@/views/Dashboard.vue') },

      {
        path: 'masterdata/:kind',
        name: 'masterdata',
        component: () => import('@/views/masterdata/MasterDataView.vue'),
        meta: { perm: 'masterdata_write', nav: 'masterdata' },
      },
      { path: 'employees', name: 'employees', component: () => import('@/views/masterdata/EmployeesView.vue') },
      {
        path: 'accounts',
        name: 'accounts',
        component: () => import('@/views/masterdata/AccountsView.vue'),
        meta: { perm: 'account_manage' },
      },

      {
        path: 'production-orders',
        name: 'production-orders',
        component: () => import('@/views/production/ProductionOrdersView.vue'),
      },
      {
        path: 'production-orders/:id',
        name: 'production-order-detail',
        component: () => import('@/views/production/ProductionOrderDetail.vue'),
      },
      {
        path: 'cutting-tasks',
        name: 'cutting-tasks',
        component: () => import('@/views/production/CuttingTasksView.vue'),
        meta: { perm: 'cutting_read' },
      },

      { path: 'reports', name: 'reports', component: () => import('@/views/reporting/ReportsView.vue') },
      {
        path: 'rework',
        name: 'rework',
        component: () => import('@/views/reporting/ReworkView.vue'),
        meta: { perm: 'rework_write' },
      },

      {
        path: 'piece-rates',
        name: 'piece-rates',
        component: () => import('@/views/wages/PieceRatesView.vue'),
        meta: { perm: 'wage_read' },
      },
      {
        path: 'wage-settlements',
        name: 'wage-settlements',
        component: () => import('@/views/wages/SettlementsView.vue'),
        meta: { perm: 'wage_read' },
      },

      {
        path: 'inventory/material-stocks',
        name: 'material-stocks',
        component: () => import('@/views/inventory/MaterialStocksView.vue'),
      },
      {
        path: 'inventory/transfers',
        name: 'transfers',
        component: () => import('@/views/inventory/TransfersView.vue'),
        meta: { perm: 'inventory_write' },
      },

      {
        path: 'purchase/orders',
        name: 'purchase-orders',
        component: () => import('@/views/purchase/PurchaseOrdersView.vue'),
        meta: { perm: 'purchase_write' },
      },
      {
        path: 'purchase/receipts',
        name: 'purchase-receipts',
        component: () => import('@/views/purchase/PurchaseReceiptsView.vue'),
        meta: { perm: 'purchase_write' },
      },

      {
        path: 'outsource',
        name: 'outsource',
        component: () => import('@/views/outsource/OutsourceView.vue'),
        meta: { perm: 'outsource_write' },
      },
      {
        path: 'finished-inbounds',
        name: 'finished-inbounds',
        component: () => import('@/views/finished/FinishedInboundView.vue'),
        meta: { perm: 'finished_write' },
      },

      {
        path: 'sales/orders',
        name: 'sales-orders',
        component: () => import('@/views/sales/SalesOrdersView.vue'),
        meta: { perm: 'sales_write' },
      },
      {
        path: 'sales/shipments',
        name: 'sales-shipments',
        component: () => import('@/views/sales/ShipmentsView.vue'),
        meta: { perm: 'sales_write' },
      },
      {
        path: 'sales/fulfillment',
        name: 'fulfillment-board',
        component: () => import('@/views/sales/FulfillmentBoardView.vue'),
        meta: { perm: 'sales_write' },
      },

      {
        path: 'returns',
        name: 'returns',
        component: () => import('@/views/returns/ReturnsView.vue'),
        meta: { perm: 'returns_write' },
      },

      {
        path: 'finance',
        name: 'finance',
        component: () => import('@/views/finance/FinanceView.vue'),
        meta: { perm: 'finance_read' },
      },
    ],
  },
  { path: '/:pathMatch(.*)*', redirect: '/dashboard' },
]

const router = createRouter({
  history: createWebHistory(),
  routes,
})

router.beforeEach(async (to) => {
  if (to.meta.public) return true
  if (!getToken()) {
    return { path: '/login', query: { redirect: to.fullPath } }
  }
  const auth = useAuthStore()
  if (!auth.loaded) {
    try {
      await auth.fetchMe()
    } catch {
      return { path: '/login' }
    }
  }
  if (auth.mustChangePassword && to.path !== '/change-password') {
    return { path: '/change-password' }
  }
  if (to.meta.perm && !auth.can(to.meta.perm as string)) {
    return { path: '/dashboard' }
  }
  return true
})

export default router
