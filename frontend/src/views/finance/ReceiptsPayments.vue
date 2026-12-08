<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input v-model="keyword" placeholder="搜索单号/对象" clearable style="width: 220px">
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="direction" placeholder="全部方向" clearable style="width: 140px" @change="reload">
        <el-option label="收款" value="RECEIPT" />
        <el-option label="付款" value="PAYMENT" />
      </el-select>
      <el-select v-model="partyType" placeholder="全部对象类型" clearable style="width: 150px" @change="reload">
        <el-option label="客户" value="CUSTOMER" />
        <el-option label="供应商" value="SUPPLIER" />
      </el-select>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_finance')" type="primary" :icon="Plus" @click="openCreate">
        新增收付款
      </el-button>
    </div>

    <el-table :data="displayRows" v-loading="loading" border stripe>
      <el-table-column prop="pv_no" label="单号" min-width="130" />
      <el-table-column label="方向" width="90">
        <template #default="{ row }">
          <el-tag :type="row.direction === 'RECEIPT' ? 'success' : 'warning'" size="small">
            {{ directionText(row.direction) }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="对象类型" width="110">
        <template #default="{ row }">{{ partyTypeText(row.party_type) }}</template>
      </el-table-column>
      <el-table-column prop="party_name" label="对象" min-width="140" />
      <el-table-column label="金额" min-width="120" align="right">
        <template #default="{ row }"><span class="money">￥{{ row.amount }}</span></template>
      </el-table-column>
      <el-table-column label="已核销" min-width="110" align="right">
        <template #default="{ row }">
          <span class="money">￥{{ allocatedOf(row).toFixed(2) }}</span>
        </template>
      </el-table-column>
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="allocStatusType(row)" size="small">{{ allocStatusText(row) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="method" label="方式" min-width="100" />
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="100" fixed="right">
        <template #default="{ row }">
          <el-button
            v-if="auth.has('manage_finance')"
            size="small"
            type="primary"
            link
            @click="openAllocate(row)"
          >
            核销
          </el-button>
        </template>
      </el-table-column>
      <template #empty><el-empty description="暂无数据" /></template>
    </el-table>

    <div class="pager">
      <el-pagination
        layout="total, prev, pager, next"
        :total="total"
        :page-size="pageSize"
        :current-page="page"
        @current-change="onPage"
      />
    </div>

    <!-- 新增收付款 -->
    <el-dialog v-model="dialog" title="新增收付款" width="540px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="方向" required>
          <el-radio-group v-model="form.direction">
            <el-radio value="RECEIPT">收款</el-radio>
            <el-radio value="PAYMENT">付款</el-radio>
          </el-radio-group>
        </el-form-item>
        <el-form-item label="对象类型" required>
          <el-radio-group v-model="form.party_type" @change="form.party_id = null">
            <el-radio value="CUSTOMER">客户</el-radio>
            <el-radio value="SUPPLIER">供应商</el-radio>
          </el-radio-group>
        </el-form-item>
        <el-form-item :label="form.party_type === 'CUSTOMER' ? '客户' : '供应商'" required>
          <el-select v-model="form.party_id" filterable placeholder="请选择" style="width: 100%">
            <el-option
              v-for="p in form.party_type === 'CUSTOMER' ? customers : suppliers"
              :key="p.id"
              :label="`${p.code} ${p.name}`"
              :value="p.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="金额" required>
          <el-input v-model="form.amount" placeholder="金额，如 1200.00" />
        </el-form-item>
        <el-form-item label="方式">
          <el-input v-model="form.method" placeholder="如 现金 / 转账" />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" type="textarea" :rows="2" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">保存</el-button>
      </template>
    </el-dialog>

    <!-- 核销 -->
    <el-dialog v-model="allocDialog" title="收付款核销" width="760px">
      <div class="muted" style="margin-bottom: 8px" v-if="allocTarget">
        单号 {{ allocTarget.pv_no }} · {{ directionText(allocTarget.direction) }} ·
        {{ allocTarget.party_name }} · 金额 ￥{{ allocTarget.amount }}
      </div>
      <el-table :data="allocations" border>
        <el-table-column label="目标类型" width="150">
          <template #default="{ row }">
            <el-select v-model="row.target_type" style="width: 100%" @change="row.target_id = null">
              <el-option label="应收" value="RECEIVABLE" />
              <el-option label="应付" value="PAYABLE" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="目标单据">
          <template #default="{ row }">
            <el-select v-model="row.target_id" filterable placeholder="选择应收/应付单" style="width: 100%">
              <el-option
                v-for="t in targetsOf(row.target_type)"
                :key="t.id"
                :label="targetLabel(t, row.target_type)"
                :value="t.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="核销金额" width="150">
          <template #default="{ row }">
            <el-input v-model="row.amount" placeholder="0.00" />
          </template>
        </el-table-column>
        <el-table-column label="" width="70">
          <template #default="{ $index }">
            <el-button link type="danger" @click="allocations.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请添加核销明细" /></template>
      </el-table>
      <el-button link type="primary" :icon="Plus" style="margin-top: 8px" @click="addAllocRow">
        添加核销行
      </el-button>
      <template #footer>
        <el-button @click="allocDialog = false">取消</el-button>
        <el-button type="primary" :loading="allocSaving" @click="submitAllocate">提交核销</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus, Search } from '@element-plus/icons-vue'
import { financeApi, masterApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const direction = ref('')
const partyType = ref('')
const loading = ref(false)

const customers = ref<any[]>([])
const suppliers = ref<any[]>([])
const receivables = ref<any[]>([])
const payables = ref<any[]>([])

// 本次会话内已核销金额（后端列表未返回该字段）
const allocatedMap = reactive<Record<string, number>>({})

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  direction: 'RECEIPT',
  party_type: 'CUSTOMER',
  party_id: null,
  amount: '',
  method: '',
  remark: '',
})

const allocDialog = ref(false)
const allocSaving = ref(false)
const allocTarget = ref<any>(null)
const allocations = ref<any[]>([])

const displayRows = computed(() => {
  const kw = keyword.value.trim().toLowerCase()
  if (!kw) return rows.value
  return rows.value.filter(
    (r) =>
      (r.pv_no || '').toLowerCase().includes(kw) ||
      (r.party_name || '').toLowerCase().includes(kw),
  )
})

function directionText(d: string) {
  return ({ RECEIPT: '收款', PAYMENT: '付款' } as any)[d] || d
}
function partyTypeText(t: string) {
  return ({ CUSTOMER: '客户', SUPPLIER: '供应商' } as any)[t] || t
}
function fmt(t: string) {
  if (!t) return '-'
  return new Date(t).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false })
}
function num(v: any) {
  return parseFloat(v) || 0
}
function allocatedOf(row: any) {
  return allocatedMap[row.id] || 0
}
function allocStatusText(row: any) {
  const a = allocatedOf(row)
  if (a <= 0) return '未核销'
  if (a < num(row.amount)) return '部分核销'
  return '已核销'
}
function allocStatusType(row: any): any {
  const a = allocatedOf(row)
  if (a <= 0) return 'info'
  if (a < num(row.amount)) return 'warning'
  return 'success'
}

function targetsOf(type: string) {
  return type === 'RECEIVABLE' ? receivables.value : payables.value
}
function targetLabel(t: any, type: string) {
  const open = num(t.amount) - num(t.settled_amount)
  const name = type === 'RECEIVABLE' ? t.customer_name : t.supplier_name
  return `${t.doc_no} · ${name} · 未结 ￥${open.toFixed(2)}`
}

async function reload() {
  loading.value = true
  try {
    const r = await financeApi.receiptsPayments({
      page: page.value,
      page_size: pageSize.value,
      direction: direction.value || undefined,
      party_type: partyType.value || undefined,
    })
    rows.value = r.items
    total.value = r.total
  } finally {
    loading.value = false
  }
}

function onPage(p: number) {
  page.value = p
  reload()
}

function openCreate() {
  form.direction = 'RECEIPT'
  form.party_type = 'CUSTOMER'
  form.party_id = null
  form.amount = ''
  form.method = ''
  form.remark = ''
  dialog.value = true
}

async function save() {
  if (!form.party_id) return ElMessage.warning('请选择对象')
  if (!form.amount) return ElMessage.warning('请填写金额')
  saving.value = true
  try {
    await financeApi.createReceiptPayment({
      direction: form.direction,
      party_type: form.party_type,
      party_id: form.party_id,
      amount: String(form.amount),
      method: form.method || undefined,
      remark: form.remark || undefined,
    })
    ElMessage.success('已新增收付款')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

function addAllocRow() {
  allocations.value.push({ target_type: 'RECEIVABLE', target_id: null, amount: '' })
}

async function openAllocate(row: any) {
  allocTarget.value = row
  allocations.value = [{ target_type: 'RECEIVABLE', target_id: null, amount: '' }]
  try {
    const [ar, ap] = await Promise.all([
      financeApi.receivables({ page: 1, page_size: 500 }),
      financeApi.payables({ page: 1, page_size: 500 }),
    ])
    receivables.value = ar.items.filter((x: any) => x.status !== 'SETTLED')
    payables.value = ap.items.filter((x: any) => x.status !== 'SETTLED')
  } catch {
    /* ignore */
  }
  allocDialog.value = true
}

async function submitAllocate() {
  if (allocations.value.length === 0) return ElMessage.warning('请至少添加一条核销明细')
  for (const a of allocations.value) {
    if (!a.target_id) return ElMessage.warning('请选择目标单据')
    if (!a.amount || num(a.amount) <= 0) return ElMessage.warning('请填写大于 0 的核销金额')
  }
  allocSaving.value = true
  try {
    const payload = allocations.value.map((a) => ({
      target_type: a.target_type,
      target_id: a.target_id,
      amount: String(a.amount),
    }))
    const res: any = await financeApi.allocate(allocTarget.value.id, payload)
    const sum = num(res?.allocated)
    allocatedMap[allocTarget.value.id] = (allocatedMap[allocTarget.value.id] || 0) + sum
    ElMessage.success('核销成功')
    allocDialog.value = false
    await reload()
  } finally {
    allocSaving.value = false
  }
}

onMounted(async () => {
  try {
    const [cs, ss] = await Promise.all([
      masterApi.all('customers'),
      masterApi.all('suppliers'),
    ])
    customers.value = cs
    suppliers.value = ss
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
