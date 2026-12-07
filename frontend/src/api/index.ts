import http from './http'

export interface Page<T> {
  items: T[]
  total: number
  page: number
  page_size: number
}

export interface LoginResp {
  token: string
  must_change_password: boolean
  display_name: string
  roles: string[]
}

export interface MeResp {
  account_id: string
  username: string
  display_name: string
  must_change_password: boolean
  roles: string[]
  groups: string[]
  permissions: string[]
}

// ----------------------------- 认证 / 账号 -----------------------------

export const authApi = {
  login: (body: { username: string; password: string }) => http.post<any, LoginResp>('/auth/login', body),
  logout: () => http.post('/auth/logout'),
  me: () => http.get<any, MeResp>('/auth/me'),
  changePassword: (body: { old_password: string; new_password: string }) =>
    http.post('/auth/change-password', body),
}

export const accountApi = {
  list: (params: any) => http.get<any, Page<any>>('/accounts', { params }),
  get: (id: string) => http.get<any, any>(`/accounts/${id}`),
  create: (body: any) => http.post('/accounts', body),
  update: (id: string, body: any) => http.patch(`/accounts/${id}`, body),
  setStatus: (id: string, body: { is_active: boolean }) => http.post(`/accounts/${id}/status`, body),
  setRoles: (id: string, roles: string[]) => http.post(`/accounts/${id}/roles`, { roles }),
  setGroups: (id: string, groups: string[]) => http.post(`/accounts/${id}/groups`, { groups }),
  resetPassword: (id: string, new_password: string) =>
    http.post(`/accounts/${id}/reset-password`, { new_password }),
  roles: () => http.get<any, any[]>('/roles'),
}

// ----------------------------- 基础资料 / 员工 -----------------------------

export const masterApi = {
  list: (kind: string, params: any) => http.get<any, Page<any>>(`/masterdata/${kind}`, { params }),
  all: async (kind: string, isActive = true) => {
    const res = await http.get<any, Page<any>>(`/masterdata/${kind}`, {
      params: { page: 1, page_size: 200, is_active: isActive },
    })
    return res.items
  },
  create: (kind: string, body: any) => http.post(`/masterdata/${kind}`, body),
  update: (kind: string, id: string, body: any) => http.patch(`/masterdata/${kind}/${id}`, body),
  setStatus: (kind: string, id: string, is_active: boolean) =>
    http.post(`/masterdata/${kind}/${id}/status`, { is_active }),
}

export const employeeApi = {
  list: (params: any) => http.get<any, Page<any>>('/employees', { params }),
  create: (body: any) => http.post('/employees', body),
  update: (id: string, body: any) => http.patch(`/employees/${id}`, body),
  setStatus: (id: string, is_active: boolean) => http.post(`/employees/${id}/status`, { is_active }),
}

// ----------------------------- 生产单 / 裁床 -----------------------------

export const productionApi = {
  list: (params: any) => http.get<any, Page<any>>('/production-orders', { params }),
  get: (id: string) => http.get<any, any>(`/production-orders/${id}`),
  create: (body: any) => http.post<any, any>('/production-orders', body),
  update: (id: string, body: any) => http.patch(`/production-orders/${id}`, body),
  confirm: (id: string, version: number) => http.post(`/production-orders/${id}/confirm`, { version }),
  close: (id: string, version: number) => http.post(`/production-orders/${id}/close`, { version }),
  upsertSpec: (id: string, body: any) => http.post(`/production-orders/${id}/specs`, body),
  setAssignments: (id: string, body: any) => http.post(`/production-orders/${id}/assignments`, body),
  createReportCode: (id: string, spec_id: string) =>
    http.post<any, any>(`/production-orders/${id}/report-codes`, { spec_id }),

  cuttingList: (params: any) => http.get<any, Page<any>>('/cutting-tasks', { params }),
  cuttingCreate: (body: any) => http.post('/cutting-tasks', body),
  cuttingComplete: (id: string, body: any) => http.post(`/cutting-tasks/${id}/complete`, body),
  cuttingCorrect: (id: string, body: any) => http.post(`/cutting-tasks/${id}/correct`, body),
}

// ----------------------------- 报工 / 返工 -----------------------------

export const reportApi = {
  self: (body: any) => http.post('/work-reports/self', body),
  leader: (items: any[]) => http.post('/work-reports/leader', { items }),
  list: (params: any) => http.get<any, Page<any>>('/work-reports', { params }),
  review: (id: string, body: any) => http.post(`/work-reports/${id}/review`, body),
  setPrice: (id: string, rate_amount: string) => http.post(`/work-reports/${id}/set-price`, { rate_amount }),

  reworkList: (params: any) => http.get<any, Page<any>>('/rework-tasks', { params }),
  reworkComplete: (id: string, body: any) => http.post(`/rework-tasks/${id}/complete`, body),
  reworkRemake: (id: string, body: any) => http.post(`/rework-tasks/${id}/remake`, body),

  codeInfo: (code: string) => http.get<any, any>(`/report-codes/${encodeURIComponent(code)}`),
}

// ----------------------------- 工资 -----------------------------

export const wageApi = {
  rates: (params: any) => http.get<any, Page<any>>('/piece-rates', { params }),
  createRate: (body: any) => http.post('/piece-rates', body),
  settlements: (params: any) => http.get<any, Page<any>>('/wage-settlements', { params }),
  settlement: (id: string) => http.get<any, any>(`/wage-settlements/${id}`),
  generate: (month: string) => http.post('/wage-settlements/generate', { month }),
  lock: (id: string, version: number) => http.post(`/wage-settlements/${id}/lock`, { version }),
  addSupplement: (id: string, body: any) => http.post(`/wage-settlements/${id}/supplements`, body),
}

// ----------------------------- 库存 -----------------------------

export const inventoryApi = {
  materialStocks: (params: any) => http.get<any, Page<any>>('/inventory/material-stocks', { params }),
  materialLedger: (params: any) => http.get<any, Page<any>>('/inventory/material-ledger', { params }),
  finishedStocks: (params: any) => http.get<any, Page<any>>('/inventory/finished-stocks', { params }),
  createTransfer: (body: any) => http.post('/inventory/transfers', body),
  postTransfer: (id: string) => http.post(`/inventory/transfers/${id}/post`),
  createStocktake: (body: any) => http.post('/inventory/stocktakes', body),
  postStocktake: (id: string) => http.post(`/inventory/stocktakes/${id}/post`),
}

// ----------------------------- 采购 -----------------------------

export const purchaseApi = {
  orders: (params: any) => http.get<any, Page<any>>('/purchase-orders', { params }),
  order: (id: string) => http.get<any, any>(`/purchase-orders/${id}`),
  createOrder: (body: any) => http.post('/purchase-orders', body),
  confirmOrder: (id: string, version: number) => http.post(`/purchase-orders/${id}/confirm`, { version }),
  closeOrder: (id: string, version: number) => http.post(`/purchase-orders/${id}/close`, { version }),
  createReceipt: (body: any) => http.post('/purchase-receipts', body),
  postReceipt: (id: string) => http.post(`/purchase-receipts/${id}/post`),
  createReversal: (body: any) => http.post('/purchase-receipts/reversals', body),
}

// ----------------------------- 外协 -----------------------------

export const outsourceApi = {
  list: (params: any) => http.get<any, Page<any>>('/outsource-orders', { params }),
  create: (body: any) => http.post('/outsource-orders', body),
  issue: (body: any) => http.post('/outsource-issues', body),
  receipt: (body: any) => http.post('/outsource-receipts', body),
  defects: () => http.get<any, any[]>('/outsource-defects'),
  handleDefect: (id: string, body: any) => http.post(`/outsource-defects/${id}/handle`, body),
}

// ----------------------------- 成品入库 -----------------------------

export const finishedApi = {
  list: (params: any) => http.get<any, Page<any>>('/finished-inbounds', { params }),
  create: (body: any) => http.post('/finished-inbounds', body),
  post: (id: string) => http.post(`/finished-inbounds/${id}/post`),
}

// ----------------------------- 销售 / 配货 / 发货 -----------------------------

export const salesApi = {
  orders: (params: any) => http.get<any, Page<any>>('/sales-orders', { params }),
  order: (id: string) => http.get<any, any>(`/sales-orders/${id}`),
  createOrder: (body: any) => http.post('/sales-orders', body),
  confirmOrder: (id: string, version: number) => http.post(`/sales-orders/${id}/confirm`, { version }),
  closeOrder: (id: string, version: number) => http.post(`/sales-orders/${id}/close`, { version }),
  createAllocation: (body: any) => http.post('/allocations', body),
  confirmAllocation: (id: string) => http.post(`/allocations/${id}/confirm`),
  cancelAllocation: (id: string) => http.post(`/allocations/${id}/cancel`),
  createShipment: (body: any) => http.post('/shipments', body),
  postShipment: (id: string) => http.post(`/shipments/${id}/post`),
  fulfillmentBoard: (params: any) => http.get<any, Page<any>>('/fulfillment-board', { params }),
}

// ----------------------------- 退货 / 换货 -----------------------------

export const returnsApi = {
  list: (params: any) => http.get<any, Page<any>>('/sales-returns', { params }),
  create: (body: any) => http.post('/sales-returns', body),
  receive: (id: string, warehouse_id?: string) => http.post(`/sales-returns/${id}/receive`, { warehouse_id }),
  accept: (id: string, body: any) => http.post(`/sales-returns/${id}/accept`, body),
  createExchange: (body: any) => http.post('/exchanges', body),
  postExchange: (id: string) => http.post(`/exchanges/${id}/post`),
}

// ----------------------------- 财务 -----------------------------

export const financeApi = {
  candidates: (params: any) => http.get<any, Page<any>>('/finance/candidates', { params }),
  confirmCandidate: (id: string, body: any) => http.post(`/finance/candidates/${id}/confirm`, body),
  ignoreCandidate: (id: string, reason: string) => http.post(`/finance/candidates/${id}/ignore`, { reason }),
  receivablesPayables: (params: any) => http.get<any, Page<any>>('/finance/receivables-payables', { params }),
  rp: (id: string) => http.get<any, any>(`/finance/receivables-payables/${id}`),
  payments: (params: any) => http.get<any, Page<any>>('/finance/payments', { params }),
  createPayment: (body: any) => http.post('/finance/payments', body),
  reversePayment: (id: string, body: any = {}) => http.post(`/finance/payments/${id}/reverse`, body),
  expenses: (params: any) => http.get<any, Page<any>>('/finance/expenses', { params }),
  createExpense: (body: any) => http.post('/finance/expenses', body),
  reconciliations: (params: any) => http.get<any, Page<any>>('/finance/reconciliations', { params }),
  createReconciliation: (body: any) => http.post('/finance/reconciliations', body),
}
