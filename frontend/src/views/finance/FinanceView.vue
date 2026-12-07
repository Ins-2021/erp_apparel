<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">财务</h2>
    </div>

    <el-tabs v-model="tab">
      <!-- 财务候选 -->
      <el-tab-pane label="财务候选" name="candidates">
        <div class="toolbar">
          <el-select v-model="candQuery.status" placeholder="状态" clearable style="width: 140px" @change="loadCandidates(1)">
            <el-option label="待处理" value="PENDING" />
            <el-option label="已确认" value="CONFIRMED" />
            <el-option label="已忽略" value="IGNORED" />
          </el-select>
          <el-select v-model="candQuery.kind" placeholder="类型" clearable style="width: 180px" @change="loadCandidates(1)">
            <el-option label="销售应收" value="SALES_RECEIVABLE" />
            <el-option label="退货调整" value="SALES_RETURN_ADJUST" />
            <el-option label="采购应付" value="PURCHASE_PAYABLE" />
          </el-select>
          <el-button @click="loadCandidates(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
        </div>
        <el-table :data="candidates" v-loading="loading.candidates" border stripe>
          <el-table-column prop="candidate_no" label="候选号" width="160" />
          <el-table-column prop="kind" label="类型" width="160" />
          <el-table-column prop="source_no" label="来源单号" width="150" />
          <el-table-column prop="partner_name_snapshot" label="往来方" min-width="150" />
          <el-table-column prop="source_date" label="来源日期" width="120" class-name="num" />
          <el-table-column prop="qty" label="数量" width="100" align="right" class-name="num" />
          <el-table-column prop="unit_price" label="单价" width="100" align="right" class-name="num" />
          <el-table-column prop="amount" label="金额" width="120" align="right" class-name="num" />
          <el-table-column label="状态" width="100">
            <template #default="{ row }">
              <el-tag :type="candStatusType(row.status)" size="small">{{ candStatusText(row.status) }}</el-tag>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="150" fixed="right">
            <template #default="{ row }">
              <template v-if="row.status === 'PENDING'">
                <el-button link type="success" @click="openConfirm(row)">确认</el-button>
                <el-button link type="danger" @click="openIgnore(row)">忽略</el-button>
              </template>
              <span v-else class="muted">-</span>
            </template>
          </el-table-column>
          <template #empty><span class="muted">暂无数据</span></template>
        </el-table>
        <div class="pager">
          <el-pagination layout="total, prev, pager, next" :total="candTotal" :page-size="candQuery.page_size" :current-page="candQuery.page" @current-change="loadCandidates" />
        </div>
      </el-tab-pane>

      <!-- 应收应付 -->
      <el-tab-pane label="应收应付" name="rp">
        <div class="toolbar">
          <el-select v-model="rpQuery.kind" placeholder="类型" clearable style="width: 140px" @change="loadRp(1)">
            <el-option label="应收" value="AR" />
            <el-option label="应付" value="AP" />
          </el-select>
          <el-select v-model="rpQuery.status" placeholder="状态" clearable style="width: 140px" @change="loadRp(1)">
            <el-option label="未结" value="OPEN" />
            <el-option label="已结" value="SETTLED" />
          </el-select>
          <el-button @click="loadRp(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
        </div>
        <el-table :data="rpRows" v-loading="loading.rp" border stripe>
          <el-table-column prop="kind" label="类型" width="90">
            <template #default="{ row }">{{ row.kind === 'AR' ? '应收' : '应付' }}</template>
          </el-table-column>
          <el-table-column prop="partner_name_snapshot" label="往来方" min-width="150" />
          <el-table-column prop="amount" label="金额" width="120" align="right" class-name="num" />
          <el-table-column prop="settled_amount" label="已结金额" width="120" align="right" class-name="num" />
          <el-table-column label="未结余额" width="120" align="right" class-name="num">
            <template #default="{ row }"><span class="num">{{ openAmount(row) }}</span></template>
          </el-table-column>
          <el-table-column prop="source_date" label="来源日期" width="120" class-name="num" />
          <el-table-column prop="due_date" label="到期日" width="120" class-name="num" />
          <el-table-column label="状态" width="100">
            <template #default="{ row }">
              <el-tag :type="row.status === 'SETTLED' ? 'success' : 'warning'" size="small">
                {{ row.status === 'SETTLED' ? '已结' : '未结' }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="90" fixed="right">
            <template #default="{ row }"><el-button link type="primary" @click="openRpDetail(row)">详情</el-button></template>
          </el-table-column>
          <template #empty><span class="muted">暂无数据</span></template>
        </el-table>
        <div class="pager">
          <el-pagination layout="total, prev, pager, next" :total="rpTotal" :page-size="rpQuery.page_size" :current-page="rpQuery.page" @current-change="loadRp" />
        </div>
      </el-tab-pane>

      <!-- 收付款 -->
      <el-tab-pane label="收付款" name="payments">
        <div class="toolbar">
          <el-button v-if="auth.can('finance_write')" type="primary" @click="openPayment"><el-icon><Plus /></el-icon>&nbsp;新增收付款</el-button>
          <el-select v-model="payQuery.direction" placeholder="方向" clearable style="width: 140px" @change="loadPayments(1)">
            <el-option label="收款" value="RECEIPT" />
            <el-option label="付款" value="PAYMENT" />
          </el-select>
          <el-button @click="loadPayments(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
        </div>
        <el-table :data="payments" v-loading="loading.payments" border stripe>
          <el-table-column prop="payment_no" label="单号" width="170" />
          <el-table-column label="方向" width="90">
            <template #default="{ row }">{{ row.direction === 'RECEIPT' ? '收款' : '付款' }}</template>
          </el-table-column>
          <el-table-column prop="partner_name_snapshot" label="往来方" min-width="150" />
          <el-table-column prop="amount" label="金额" width="130" align="right" class-name="num" />
          <el-table-column prop="occurred_on" label="发生日期" width="120" class-name="num" />
          <el-table-column label="反向单" width="130">
            <template #default="{ row }">
              <el-tag v-if="row.reversed_payment_id" type="info" size="small">冲正单</el-tag>
              <span v-else class="muted">-</span>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="110" fixed="right">
            <template #default="{ row }">
              <el-button v-if="auth.can('finance_write') && !row.reversed_payment_id" link type="danger" @click="reversePay(row)">冲正</el-button>
            </template>
          </el-table-column>
          <template #empty><span class="muted">暂无数据</span></template>
        </el-table>
        <div class="pager">
          <el-pagination layout="total, prev, pager, next" :total="payTotal" :page-size="payQuery.page_size" :current-page="payQuery.page" @current-change="loadPayments" />
        </div>
      </el-tab-pane>

      <!-- 费用 -->
      <el-tab-pane label="费用" name="expenses">
        <div class="toolbar">
          <el-button v-if="auth.can('finance_write')" type="primary" @click="openExpense"><el-icon><Plus /></el-icon>&nbsp;新增费用</el-button>
        </div>
        <el-table :data="expenses" v-loading="loading.expenses" border stripe>
          <el-table-column prop="expense_no" label="费用单号" width="160" />
          <el-table-column prop="expense_date" label="费用日期" width="120" class-name="num" />
          <el-table-column prop="category" label="类别" width="130" />
          <el-table-column prop="counterparty" label="往来方" min-width="140" />
          <el-table-column prop="summary" label="摘要" min-width="160" show-overflow-tooltip />
          <el-table-column prop="amount" label="金额" width="130" align="right" class-name="num" />
          <el-table-column prop="due_date" label="到期日" width="120" class-name="num" />
          <el-table-column prop="status" label="状态" width="100" />
          <template #empty><span class="muted">暂无数据</span></template>
        </el-table>
        <div class="pager">
          <el-pagination layout="total, prev, pager, next" :total="expTotal" :page-size="expQuery.page_size" :current-page="expQuery.page" @current-change="loadExpenses" />
        </div>
      </el-tab-pane>

      <!-- 对账 -->
      <el-tab-pane label="对账" name="recon">
        <div class="toolbar">
          <el-button v-if="auth.can('finance_write')" type="primary" @click="openRecon"><el-icon><Plus /></el-icon>&nbsp;新增对账</el-button>
        </div>
        <el-table :data="recons" v-loading="loading.recon" border stripe>
          <el-table-column prop="reconciliation_no" label="对账单号" width="160" />
          <el-table-column prop="partner_name_snapshot" label="往来方" min-width="150" />
          <el-table-column prop="period_start" label="期间起" width="120" class-name="num" />
          <el-table-column prop="period_end" label="期间止" width="120" class-name="num" />
          <el-table-column prop="closing" label="期末" width="120" align="right" class-name="num" />
          <el-table-column prop="counterparty_balance" label="对方余额" width="120" align="right" class-name="num" />
          <el-table-column prop="diff" label="差异" width="120" align="right" class-name="num" />
          <el-table-column prop="created_at" label="创建时间" width="180" class-name="num" />
          <template #empty><span class="muted">暂无数据</span></template>
        </el-table>
        <div class="pager">
          <el-pagination layout="total, prev, pager, next" :total="reconTotal" :page-size="reconQuery.page_size" :current-page="reconQuery.page" @current-change="loadRecons" />
        </div>
      </el-tab-pane>
    </el-tabs>

    <!-- 确认候选 -->
    <el-dialog v-model="confirmDialog" title="确认财务候选" width="420px">
      <el-form label-width="90px">
        <el-form-item label="候选号">{{ current?.candidate_no }}</el-form-item>
        <el-form-item label="金额">{{ current?.amount }}</el-form-item>
        <el-form-item label="到期日">
          <el-date-picker v-model="confirmDueDate" type="date" value-format="YYYY-MM-DD" placeholder="可选" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="confirmDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveConfirmCandidate">确认</el-button>
      </template>
    </el-dialog>

    <!-- 忽略候选 -->
    <el-dialog v-model="ignoreDialog" title="忽略财务候选" width="440px">
      <el-form label-width="90px">
        <el-form-item label="候选号">{{ current?.candidate_no }}</el-form-item>
        <el-form-item label="忽略原因" required>
          <el-input v-model="ignoreReason" type="textarea" placeholder="必填" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="ignoreDialog = false">取消</el-button>
        <el-button type="danger" :loading="saving" @click="saveIgnoreCandidate">忽略</el-button>
      </template>
    </el-dialog>

    <!-- 应收应付详情 -->
    <el-dialog v-model="rpDialog" title="往来项详情" width="560px">
      <el-descriptions v-if="rpDetail" :column="1" border size="small">
        <el-descriptions-item label="类型">{{ rpDetail.kind === 'AR' ? '应收' : '应付' }}</el-descriptions-item>
        <el-descriptions-item label="往来方类型">{{ rpDetail.partner_type }}</el-descriptions-item>
        <el-descriptions-item label="往来方">{{ rpDetail.partner_name_snapshot }}</el-descriptions-item>
        <el-descriptions-item label="金额">{{ rpDetail.amount }}</el-descriptions-item>
        <el-descriptions-item label="已结金额">{{ rpDetail.settled_amount }}</el-descriptions-item>
        <el-descriptions-item label="未结余额">{{ openAmount(rpDetail) }}</el-descriptions-item>
        <el-descriptions-item label="来源日期">{{ rpDetail.source_date }}</el-descriptions-item>
        <el-descriptions-item label="到期日">{{ rpDetail.due_date || '-' }}</el-descriptions-item>
        <el-descriptions-item label="状态">{{ rpDetail.status === 'SETTLED' ? '已结' : '未结' }}</el-descriptions-item>
      </el-descriptions>
      <template #footer><el-button @click="rpDialog = false">关闭</el-button></template>
    </el-dialog>

    <!-- 新增收付款 -->
    <el-dialog v-model="paymentDialog" title="新增收付款" width="760px" top="8vh">
      <el-form label-width="100px" inline>
        <el-form-item label="方向" required>
          <el-select v-model="payForm.direction" style="width: 160px">
            <el-option label="收款" value="RECEIPT" />
            <el-option label="付款" value="PAYMENT" />
          </el-select>
        </el-form-item>
        <el-form-item label="往来方类型" required>
          <el-select v-model="payForm.partner_type" style="width: 160px" @change="onPayPartnerTypeChange">
            <el-option label="客户" value="CUSTOMER" />
            <el-option label="供应商" value="SUPPLIER" />
            <el-option label="外协方" value="OUTSOURCE" />
          </el-select>
        </el-form-item>
        <el-form-item label="往来方" required>
          <el-select v-model="payForm.partner_id" filterable placeholder="请选择" style="width: 220px">
            <el-option v-for="p in payPartners" :key="p.id" :label="`${p.code || ''} ${p.name}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="金额" required>
          <el-input v-model="payForm.amount" placeholder="0.0000" style="width: 160px" />
        </el-form-item>
        <el-form-item label="发生日期">
          <el-date-picker v-model="payForm.occurred_on" type="date" value-format="YYYY-MM-DD" placeholder="默认今天" />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="payForm.remark" placeholder="备注" style="width: 200px" />
        </el-form-item>
      </el-form>

      <div class="toolbar">
        <el-button @click="addPayAlloc"><el-icon><Plus /></el-icon>&nbsp;新增分配</el-button>
        <span class="muted">分配金额之和必须等于收付款金额；收款分配应收(AR)，付款分配应付(AP)。</span>
      </div>
      <el-table :data="payForm.allocations" border>
        <el-table-column label="往来项ID (rp_id)" min-width="300">
          <template #default="{ row }"><el-input v-model="row.rp_id" placeholder="往来项ID" /></template>
        </el-table-column>
        <el-table-column label="分配金额" width="200">
          <template #default="{ row }"><el-input v-model="row.amount" placeholder="0.0000" /></template>
        </el-table-column>
        <el-table-column label="操作" width="90" fixed="right">
          <template #default="{ $index }">
            <el-button link type="danger" @click="payForm.allocations.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><span class="muted">请新增分配明细</span></template>
      </el-table>

      <template #footer>
        <el-button @click="paymentDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="savePayment">保存</el-button>
      </template>
    </el-dialog>

    <!-- 新增费用 -->
    <el-dialog v-model="expenseDialog" title="新增费用" width="520px">
      <el-form label-width="100px">
        <el-form-item label="费用日期">
          <el-date-picker v-model="expenseForm.expense_date" type="date" value-format="YYYY-MM-DD" placeholder="默认今天" />
        </el-form-item>
        <el-form-item label="类别" required><el-input v-model="expenseForm.category" placeholder="如 房租 / 水电" /></el-form-item>
        <el-form-item label="往来方"><el-input v-model="expenseForm.counterparty" /></el-form-item>
        <el-form-item label="摘要"><el-input v-model="expenseForm.summary" type="textarea" /></el-form-item>
        <el-form-item label="金额" required><el-input v-model="expenseForm.amount" placeholder="0.0000" /></el-form-item>
        <el-form-item label="到期日">
          <el-date-picker v-model="expenseForm.due_date" type="date" value-format="YYYY-MM-DD" placeholder="可选" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="expenseDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveExpense">保存</el-button>
      </template>
    </el-dialog>

    <!-- 新增对账 -->
    <el-dialog v-model="reconDialog" title="新增对账" width="560px">
      <el-form label-width="110px">
        <el-form-item label="往来方类型" required>
          <el-select v-model="reconForm.partner_type" style="width: 200px" @change="onReconPartnerTypeChange">
            <el-option label="客户" value="CUSTOMER" />
            <el-option label="供应商" value="SUPPLIER" />
            <el-option label="外协方" value="OUTSOURCE" />
          </el-select>
        </el-form-item>
        <el-form-item label="往来方" required>
          <el-select v-model="reconForm.partner_id" filterable placeholder="请选择" style="width: 260px">
            <el-option v-for="p in reconPartners" :key="p.id" :label="`${p.code || ''} ${p.name}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="期间起" required>
          <el-date-picker v-model="reconForm.period_start" type="date" value-format="YYYY-MM-DD" />
        </el-form-item>
        <el-form-item label="期间止" required>
          <el-date-picker v-model="reconForm.period_end" type="date" value-format="YYYY-MM-DD" />
        </el-form-item>
        <el-form-item label="对方余额" required><el-input v-model="reconForm.counterparty_balance" placeholder="0.0000" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="reconDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveRecon">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { financeApi, masterApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const tab = ref('candidates')
const saving = ref(false)
const current = ref<any>(null)
const loading = reactive({ candidates: false, rp: false, payments: false, expenses: false, recon: false })

const customers = ref<any[]>([])
const suppliers = ref<any[]>([])
const outsourcePartners = ref<any[]>([])

async function loadPartners() {
  if (customers.value.length || suppliers.value.length || outsourcePartners.value.length) return
  const [c, sp, os] = await Promise.all([
    masterApi.all('customers'),
    masterApi.all('suppliers'),
    masterApi.all('outsource_partners'),
  ])
  customers.value = c
  suppliers.value = sp
  outsourcePartners.value = os
}

function partnersOf(type: string) {
  if (type === 'CUSTOMER') return customers.value
  if (type === 'SUPPLIER') return suppliers.value
  if (type === 'OUTSOURCE') return outsourcePartners.value
  return []
}

// ---- 候选 ----
const candidates = ref<any[]>([])
const candTotal = ref(0)
const candQuery = reactive({ page: 1, page_size: 20, status: undefined as string | undefined, kind: undefined as string | undefined })

function candStatusText(s: string) {
  return { PENDING: '待处理', CONFIRMED: '已确认', IGNORED: '已忽略' }[s] || s
}
function candStatusType(s: string) {
  return ({ PENDING: 'warning', CONFIRMED: 'success', IGNORED: 'info' } as any)[s] || 'info'
}

async function loadCandidates(page = candQuery.page) {
  candQuery.page = page
  loading.candidates = true
  try {
    const res = await financeApi.candidates(candQuery)
    candidates.value = res.items
    candTotal.value = res.total
  } finally {
    loading.candidates = false
  }
}

const confirmDialog = ref(false)
const confirmDueDate = ref<string>('')
const ignoreDialog = ref(false)
const ignoreReason = ref('')

function openConfirm(row: any) {
  current.value = row
  confirmDueDate.value = ''
  confirmDialog.value = true
}
async function saveConfirmCandidate() {
  saving.value = true
  try {
    await financeApi.confirmCandidate(current.value.id, { due_date: confirmDueDate.value || undefined })
    ElMessage.success('已确认，已生成往来项')
    confirmDialog.value = false
    await loadCandidates()
  } finally {
    saving.value = false
  }
}

function openIgnore(row: any) {
  current.value = row
  ignoreReason.value = ''
  ignoreDialog.value = true
}
async function saveIgnoreCandidate() {
  if (!ignoreReason.value.trim()) {
    ElMessage.warning('请填写忽略原因')
    return
  }
  saving.value = true
  try {
    await financeApi.ignoreCandidate(current.value.id, ignoreReason.value.trim())
    ElMessage.success('已忽略')
    ignoreDialog.value = false
    await loadCandidates()
  } finally {
    saving.value = false
  }
}

// ---- 应收应付 ----
const rpRows = ref<any[]>([])
const rpTotal = ref(0)
const rpQuery = reactive({ page: 1, page_size: 20, kind: undefined as string | undefined, status: undefined as string | undefined })
const rpDialog = ref(false)
const rpDetail = ref<any>(null)

function openAmount(row: any) {
  const a = Number(row?.amount || 0)
  const s = Number(row?.settled_amount || 0)
  return (a - s).toFixed(4)
}

async function loadRp(page = rpQuery.page) {
  rpQuery.page = page
  loading.rp = true
  try {
    const res = await financeApi.receivablesPayables(rpQuery)
    rpRows.value = res.items
    rpTotal.value = res.total
  } finally {
    loading.rp = false
  }
}

async function openRpDetail(row: any) {
  rpDetail.value = await financeApi.rp(row.id)
  rpDialog.value = true
}

// ---- 收付款 ----
const payments = ref<any[]>([])
const payTotal = ref(0)
const payQuery = reactive({ page: 1, page_size: 20, direction: undefined as string | undefined })
const paymentDialog = ref(false)
const payForm = reactive<any>({ direction: 'RECEIPT', partner_type: 'CUSTOMER', partner_id: undefined, amount: '', occurred_on: '', remark: '', allocations: [] as any[] })

const payPartners = computed(() => partnersOf(payForm.partner_type))

function onPayPartnerTypeChange() {
  payForm.partner_id = undefined
}

async function loadPayments(page = payQuery.page) {
  payQuery.page = page
  loading.payments = true
  try {
    const res = await financeApi.payments(payQuery)
    payments.value = res.items
    payTotal.value = res.total
  } finally {
    loading.payments = false
  }
}

function openPayment() {
  loadPartners()
  Object.assign(payForm, {
    direction: 'RECEIPT',
    partner_type: 'CUSTOMER',
    partner_id: undefined,
    amount: '',
    occurred_on: '',
    remark: '',
    allocations: [{ rp_id: '', amount: '' }],
  })
  paymentDialog.value = true
}
function addPayAlloc() {
  payForm.allocations.push({ rp_id: '', amount: '' })
}

async function savePayment() {
  if (!payForm.direction || !payForm.partner_type || !payForm.partner_id) {
    ElMessage.warning('请填写方向、往来方类型与往来方')
    return
  }
  if (!payForm.amount) {
    ElMessage.warning('请填写收付款金额')
    return
  }
  const allocations: any[] = []
  for (const a of payForm.allocations) {
    if (!a.rp_id || !a.amount) {
      ElMessage.warning('请完整填写每条分配明细')
      return
    }
    allocations.push({ rp_id: a.rp_id.trim(), amount: String(a.amount) })
  }
  if (!allocations.length) {
    ElMessage.warning('请至少填写一条分配明细')
    return
  }
  saving.value = true
  try {
    await financeApi.createPayment({
      direction: payForm.direction,
      partner_type: payForm.partner_type,
      partner_id: payForm.partner_id,
      amount: String(payForm.amount),
      occurred_on: payForm.occurred_on || undefined,
      remark: payForm.remark,
      idempotency_key: crypto.randomUUID(),
      allocations,
    })
    ElMessage.success('已保存')
    paymentDialog.value = false
    await loadPayments(1)
  } finally {
    saving.value = false
  }
}

async function reversePay(row: any) {
  await ElMessageBox.confirm(`确定冲正收付款「${row.payment_no}」？将生成反向单。`, '提示', { type: 'warning' })
  await financeApi.reversePayment(row.id, {})
  ElMessage.success('已冲正')
  await loadPayments()
}

// ---- 费用 ----
const expenses = ref<any[]>([])
const expTotal = ref(0)
const expQuery = reactive({ page: 1, page_size: 20 })
const expenseDialog = ref(false)
const expenseForm = reactive<any>({ expense_date: '', category: '', counterparty: '', summary: '', amount: '', due_date: '' })

async function loadExpenses(page = expQuery.page) {
  expQuery.page = page
  loading.expenses = true
  try {
    const res = await financeApi.expenses(expQuery)
    expenses.value = res.items
    expTotal.value = res.total
  } finally {
    loading.expenses = false
  }
}

function openExpense() {
  Object.assign(expenseForm, { expense_date: '', category: '', counterparty: '', summary: '', amount: '', due_date: '' })
  expenseDialog.value = true
}

async function saveExpense() {
  if (!expenseForm.category || !expenseForm.amount) {
    ElMessage.warning('请填写费用类别与金额')
    return
  }
  saving.value = true
  try {
    await financeApi.createExpense({
      expense_date: expenseForm.expense_date || undefined,
      category: expenseForm.category,
      counterparty: expenseForm.counterparty,
      summary: expenseForm.summary,
      amount: String(expenseForm.amount),
      due_date: expenseForm.due_date || undefined,
    })
    ElMessage.success('已保存')
    expenseDialog.value = false
    await loadExpenses(1)
  } finally {
    saving.value = false
  }
}

// ---- 对账 ----
const recons = ref<any[]>([])
const reconTotal = ref(0)
const reconQuery = reactive({ page: 1, page_size: 20 })
const reconDialog = ref(false)
const reconForm = reactive<any>({ partner_type: 'CUSTOMER', partner_id: undefined, period_start: '', period_end: '', counterparty_balance: '' })

const reconPartners = computed(() => partnersOf(reconForm.partner_type))
function onReconPartnerTypeChange() {
  reconForm.partner_id = undefined
}

async function loadRecons(page = reconQuery.page) {
  reconQuery.page = page
  loading.recon = true
  try {
    const res = await financeApi.reconciliations(reconQuery)
    recons.value = res.items
    reconTotal.value = res.total
  } finally {
    loading.recon = false
  }
}

function openRecon() {
  loadPartners()
  Object.assign(reconForm, { partner_type: 'CUSTOMER', partner_id: undefined, period_start: '', period_end: '', counterparty_balance: '' })
  reconDialog.value = true
}

async function saveRecon() {
  if (!reconForm.partner_type || !reconForm.partner_id || !reconForm.period_start || !reconForm.period_end) {
    ElMessage.warning('请填写往来方类型、往来方与对账期间')
    return
  }
  saving.value = true
  try {
    await financeApi.createReconciliation({
      partner_type: reconForm.partner_type,
      partner_id: reconForm.partner_id,
      period_start: reconForm.period_start,
      period_end: reconForm.period_end,
      counterparty_balance: String(reconForm.counterparty_balance || '0'),
    })
    ElMessage.success('已保存对账快照')
    reconDialog.value = false
    await loadRecons(1)
  } finally {
    saving.value = false
  }
}

loadPartners()
loadCandidates(1)
loadRp(1)
loadPayments(1)
loadExpenses(1)
loadRecons(1)
</script>
