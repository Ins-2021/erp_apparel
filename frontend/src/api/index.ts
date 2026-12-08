import { get, post, patch, type Page } from './http'

export type { Page }

// ---------------- 认证 ----------------
export const authApi = {
  changePassword: (old_password: string, new_password: string) =>
    post('/auth/change-password', { old_password, new_password }),
}

// ---------------- 账号与角色 ----------------
export const accountApi = {
  roles: () => get<{ code: string; name: string }[]>('/roles'),
  list: (params?: any) => get<Page<any>>('/accounts', params),
  create: (body: any) => post('/accounts', body),
  update: (id: string, body: any) => patch(`/accounts/${id}`, body),
  resetPassword: (id: string, new_password: string) =>
    post(`/accounts/${id}/reset-password`, { new_password }),
}

// ---------------- 基础资料（通用） ----------------
export const masterApi = {
  list: (kind: string, params?: any) => get<Page<any>>(`/master/${kind}`, params),
  all: async (kind: string): Promise<any[]> => {
    const r = await get<Page<any>>(`/master/${kind}`, { page: 1, page_size: 500 })
    return r.items
  },
  get: (kind: string, id: string) => get(`/master/${kind}/${id}`),
  create: (kind: string, body: any) => post(`/master/${kind}`, body),
  update: (kind: string, id: string, body: any) => patch(`/master/${kind}/${id}`, body),
  toggle: (kind: string, id: string) => post(`/master/${kind}/${id}/toggle`),
}

// ---------------- 生产单 ----------------
export const productionApi = {
  list: (params?: any) => get<Page<any>>('/production-orders', params),
  get: (id: string) => get(`/production-orders/${id}`),
  create: (body: any) => post('/production-orders', body),
  update: (id: string, body: any) => patch(`/production-orders/${id}`, body),
  setSpecs: (id: string, specs: any[]) => post(`/production-orders/${id}/specs`, { specs }),
  confirm: (id: string) => post(`/production-orders/${id}/confirm`),
  close: (id: string) => post(`/production-orders/${id}/close`),
  cancel: (id: string) => post(`/production-orders/${id}/cancel`),
  issueReportCode: (id: string, process_id: string) =>
    post<{ code: string }>(`/production-orders/${id}/report-codes`, { process_id }),
  resolveReportCode: (code: string) => get(`/report-codes/${code}`),
}

// ---------------- 裁床 ----------------
export const cuttingApi = {
  list: (params?: any) => get<Page<any>>('/cutting-tasks', params),
  create: (body: any) => post('/cutting-tasks', body),
  cancel: (id: string) => post(`/cutting-tasks/${id}/cancel`),
}

// ---------------- 报工 / 审核 / 返工 ----------------
export const reportingApi = {
  list: (params?: any) => get<Page<any>>('/work-reports', params),
  selfReport: (body: any) => post('/work-reports/self', body),
  review: (id: string, body: any) => post(`/work-reports/${id}/review`, body),
  remake: (body: any) => post('/work-reports/remake', body),
  reworkList: (params?: any) => get<Page<any>>('/rework-tasks', params),
  completeRework: (id: string, body: any) => post(`/rework-tasks/${id}/complete`, body),
}

// ---------------- 计件工资 ----------------
export const wageApi = {
  rates: (params?: any) => get<Page<any>>('/piece-rates', params),
  createRate: (body: any) => post('/piece-rates', body),
  settlements: (params?: any) => get<Page<any>>('/wage-settlements', params),
  getSettlement: (id: string) => get(`/wage-settlements/${id}`),
  generate: (month: string) => post('/wage-settlements/generate', { month }),
  lock: (id: string) => post(`/wage-settlements/${id}/lock`),
  addSupplement: (id: string, body: any) => post(`/wage-settlements/${id}/supplements`, body),
}

// ---------------- 材料库存 ----------------
export const inventoryApi = {
  stocks: (params?: any) => get<Page<any>>('/material-stocks', params),
  txns: (params?: any) => get<Page<any>>('/material-txns', params),
  transfers: (params?: any) => get<Page<any>>('/material-transfers', params),
  getTransfer: (id: string) => get(`/material-transfers/${id}`),
  createTransfer: (body: any) => post('/material-transfers', body),
  postTransfer: (id: string) => post(`/material-transfers/${id}/post`),
  cancelTransfer: (id: string) => post(`/material-transfers/${id}/cancel`),
}

// ---------------- 采购 ----------------
export const purchaseApi = {
  orders: (params?: any) => get<Page<any>>('/purchase-orders', params),
  getOrder: (id: string) => get(`/purchase-orders/${id}`),
  createOrder: (body: any) => post('/purchase-orders', body),
  confirmOrder: (id: string) => post(`/purchase-orders/${id}/confirm`),
  closeOrder: (id: string) => post(`/purchase-orders/${id}/close`),
  cancelOrder: (id: string) => post(`/purchase-orders/${id}/cancel`),
  receipts: (params?: any) => get<Page<any>>('/purchase-receipts', params),
  getReceipt: (id: string) => get(`/purchase-receipts/${id}`),
  createReceipt: (body: any) => post('/purchase-receipts', body),
  postReceipt: (id: string) => post(`/purchase-receipts/${id}/post`),
  cancelReceipt: (id: string) => post(`/purchase-receipts/${id}/cancel`),
  reversals: (params?: any) => get<Page<any>>('/purchase-reversals', params),
  createReversal: (body: any) => post('/purchase-reversals', body),
}

// ---------------- 外协 ----------------
export const outsourceApi = {
  list: (params?: any) => get<Page<any>>('/outsource-orders', params),
  create: (body: any) => post('/outsource-orders', body),
  send: (id: string) => post(`/outsource-orders/${id}/send`),
  receive: (id: string) => post(`/outsource-orders/${id}/receive`),
  close: (id: string) => post(`/outsource-orders/${id}/close`),
  cancel: (id: string) => post(`/outsource-orders/${id}/cancel`),
}

// ---------------- 成品库存 ----------------
export const finishedApi = {
  stocks: (params?: any) => get<Page<any>>('/finished-stocks', params),
  txns: (params?: any) => get<Page<any>>('/finished-txns', params),
  inbounds: (params?: any) => get<Page<any>>('/finished-inbounds', params),
  getInbound: (id: string) => get(`/finished-inbounds/${id}`),
  createInbound: (body: any) => post('/finished-inbounds', body),
  postInbound: (id: string) => post(`/finished-inbounds/${id}/post`),
  cancelInbound: (id: string) => post(`/finished-inbounds/${id}/cancel`),
}

// ---------------- 销售 / 配货 / 发货 ----------------
export const salesApi = {
  orders: (params?: any) => get<Page<any>>('/sales-orders', params),
  getOrder: (id: string) => get(`/sales-orders/${id}`),
  createOrder: (body: any) => post('/sales-orders', body),
  confirmOrder: (id: string) => post(`/sales-orders/${id}/confirm`),
  closeOrder: (id: string) => post(`/sales-orders/${id}/close`),
  cancelOrder: (id: string) => post(`/sales-orders/${id}/cancel`),
  allocations: (params?: any) => get<Page<any>>('/allocations', params),
  getAllocation: (id: string) => get(`/allocations/${id}`),
  createAllocation: (body: any) => post('/allocations', body),
  confirmAllocation: (id: string) => post(`/allocations/${id}/confirm`),
  cancelAllocation: (id: string) => post(`/allocations/${id}/cancel`),
  shipments: (params?: any) => get<Page<any>>('/shipments', params),
  getShipment: (id: string) => get(`/shipments/${id}`),
  createShipment: (body: any) => post('/shipments', body),
  postShipment: (id: string) => post(`/shipments/${id}/post`),
  cancelShipment: (id: string) => post(`/shipments/${id}/cancel`),
  fulfillmentBoard: (params?: any) => get<Page<any>>('/fulfillment-board', params),
}

// ---------------- 退货 / 换货 ----------------
export const returnsApi = {
  list: (params?: any) => get<Page<any>>('/returns', params),
  get: (id: string) => get(`/returns/${id}`),
  create: (body: any) => post('/returns', body),
  post: (id: string) => post(`/returns/${id}/post`),
  cancel: (id: string) => post(`/returns/${id}/cancel`),
  exchanges: (params?: any) => get<Page<any>>('/exchanges', params),
  createExchange: (body: any) => post('/exchanges', body),
  postExchange: (id: string) => post(`/exchanges/${id}/post`),
  cancelExchange: (id: string) => post(`/exchanges/${id}/cancel`),
}

// ---------------- 财务 ----------------
export const financeApi = {
  receivables: (params?: any) => get<Page<any>>('/receivables', params),
  createReceivable: (body: any) => post('/receivables', body),
  payables: (params?: any) => get<Page<any>>('/payables', params),
  createPayable: (body: any) => post('/payables', body),
  receiptsPayments: (params?: any) => get<Page<any>>('/receipts-payments', params),
  createReceiptPayment: (body: any) => post('/receipts-payments', body),
  allocate: (id: string, allocations: any[]) => post(`/receipts-payments/${id}/allocate`, { allocations }),
  expenses: (params?: any) => get<Page<any>>('/expenses', params),
  createExpense: (body: any) => post('/expenses', body),
  summary: () => get<any>('/finance/summary'),
}
