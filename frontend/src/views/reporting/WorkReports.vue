<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索报工单号/订单号"
        clearable
        style="width: 240px"
        @change="onFilter"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 160px" @change="onFilter">
        <el-option label="待审核" value="PENDING_REVIEW" />
        <el-option label="已审核" value="REVIEWED" />
      </el-select>
      <el-button @click="onFilter">查询</el-button>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button
        v-if="auth.has('review_report') || auth.has('manage_production')"
        type="primary"
        :icon="Plus"
        @click="openRemake"
      >补做报工</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="report_no" label="报工单号" min-width="140" />
      <el-table-column prop="order_no" label="订单号" min-width="130" />
      <el-table-column prop="style_name" label="款式" min-width="130" />
      <el-table-column prop="process_name" label="工序" min-width="110" />
      <el-table-column label="员工" width="100">
        <template #default="{ row }">{{ row.employee_name || '-' }}</template>
      </el-table-column>
      <el-table-column prop="qty" label="数量" width="80" />
      <el-table-column label="合格/返工/次品" width="130">
        <template #default="{ row }">
          {{ row.qty_ok }} / {{ row.qty_rework }} / {{ row.qty_scrap }}
        </template>
      </el-table-column>
      <el-table-column label="单价" width="110">
        <template #default="{ row }">
          <span class="money">￥{{ row.rate_amount }}</span>
        </template>
      </el-table-column>
      <el-table-column label="工资状态" width="100">
        <template #default="{ row }">
          <el-tag :type="wageType(row.wage_state)" size="small">{{ wageText(row.wage_state) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="审核状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="报工时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.occurred_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="100" fixed="right">
        <template #default="{ row }">
          <el-button
            v-if="auth.has('review_report') && isPending(row.status)"
            size="small"
            type="primary"
            @click="openReview(row)"
          >审核</el-button>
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

    <el-dialog v-model="reviewDialog" title="审核报工" width="480px">
      <el-descriptions :column="2" border size="small" style="margin-bottom: 12px">
        <el-descriptions-item label="报工单号">{{ reviewRow.report_no }}</el-descriptions-item>
        <el-descriptions-item label="报工数量">{{ reviewRow.qty }}</el-descriptions-item>
      </el-descriptions>
      <el-form :model="reviewForm" label-width="110px">
        <el-form-item label="合格数量">
          <el-input-number v-model="reviewForm.qty_ok" :min="0" :controls="false" style="width: 100%" />
        </el-form-item>
        <el-form-item label="返工数量">
          <el-input-number v-model="reviewForm.qty_rework" :min="0" :controls="false" style="width: 100%" />
        </el-form-item>
        <el-form-item label="次品数量">
          <el-input-number v-model="reviewForm.qty_scrap" :min="0" :controls="false" style="width: 100%" />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="reviewForm.remark" type="textarea" :rows="2" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="reviewDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="submitReview">提交审核</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="remakeDialog" title="补做报工" width="520px">
      <el-form :model="remakeForm" label-width="100px">
        <el-form-item label="生产单" required>
          <el-select v-model="remakeForm.production_order_id" filterable placeholder="选择生产单" style="width: 100%">
            <el-option
              v-for="o in orders"
              :key="o.id"
              :label="`${o.order_no} ${o.style_no || ''} ${o.style_name || ''}`"
              :value="o.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="工序" required>
          <el-select v-model="remakeForm.process_id" filterable placeholder="选择工序" style="width: 100%">
            <el-option v-for="p in processes" :key="p.id" :label="`${p.code || ''} ${p.name}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="员工" required>
          <el-select v-model="remakeForm.employee_id" filterable placeholder="选择员工" style="width: 100%">
            <el-option
              v-for="e in employees"
              :key="e.id"
              :label="`${e.employee_no || ''} ${e.name}`"
              :value="e.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="数量" required>
          <el-input-number v-model="remakeForm.qty" :min="1" :controls="false" style="width: 100%" />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="remakeForm.remark" type="textarea" :rows="2" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="remakeDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="submitRemake">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus, Refresh, Search } from '@element-plus/icons-vue'
import { masterApi, productionApi, reportingApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const status = ref('')
const loading = ref(false)
const saving = ref(false)

const orders = ref<any[]>([])
const processes = ref<any[]>([])
const employees = ref<any[]>([])

const reviewDialog = ref(false)
const reviewRow = ref<any>({})
const reviewForm = reactive<any>({ qty_ok: 0, qty_rework: 0, qty_scrap: 0, remark: '' })

const remakeDialog = ref(false)
const remakeForm = reactive<any>({
  production_order_id: null,
  process_id: null,
  employee_id: null,
  qty: 1,
  remark: '',
})

function isPending(s: string) {
  return s === 'PENDING' || s === 'PENDING_REVIEW'
}
function statusText(s: string): any {
  if (isPending(s)) return '待审核'
  return ({ REVIEWED: '已审核', SETTLED: '已结算' } as any)[s] || s
}
function statusType(s: string): any {
  if (isPending(s)) return 'warning'
  return ({ REVIEWED: 'success', SETTLED: 'info' } as any)[s] || 'info'
}
function wageText(s: string): any {
  return ({ PENDING: '待处理', REVIEWED: '已审核', SETTLED: '已结算' } as any)[s] || s
}
function wageType(s: string): any {
  return ({ PENDING: 'warning', REVIEWED: 'success', SETTLED: 'info' } as any)[s] || 'info'
}
function fmt(t: string) {
  if (!t) return '-'
  return new Date(t).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false })
}

async function reload() {
  loading.value = true
  try {
    const r = await reportingApi.list({
      page: page.value,
      page_size: pageSize.value,
      keyword: keyword.value || undefined,
      status: status.value || undefined,
    })
    rows.value = r.items
    total.value = r.total
  } finally {
    loading.value = false
  }
}

function onFilter() {
  page.value = 1
  reload()
}
function onPage(p: number) {
  page.value = p
  reload()
}

function openReview(row: any) {
  reviewRow.value = row
  reviewForm.qty_ok = row.qty
  reviewForm.qty_rework = 0
  reviewForm.qty_scrap = 0
  reviewForm.remark = ''
  reviewDialog.value = true
}

async function submitReview() {
  const sum = reviewForm.qty_ok + reviewForm.qty_rework + reviewForm.qty_scrap
  if (sum !== reviewRow.value.qty) {
    ElMessage.warning(`合格 + 返工 + 次品 必须等于报工数量 ${reviewRow.value.qty}`)
    return
  }
  saving.value = true
  try {
    const body: any = {
      qty_ok: reviewForm.qty_ok,
      qty_rework: reviewForm.qty_rework,
      qty_scrap: reviewForm.qty_scrap,
    }
    if (reviewForm.remark) body.remark = reviewForm.remark
    const r = await reportingApi.review(reviewRow.value.id, body)
    if (r && r.rework_task_no) {
      ElMessage.success(`审核完成，已生成返工任务 ${r.rework_task_no}`)
    } else {
      ElMessage.success('审核完成')
    }
    reviewDialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

function openRemake() {
  remakeForm.production_order_id = null
  remakeForm.process_id = null
  remakeForm.employee_id = null
  remakeForm.qty = 1
  remakeForm.remark = ''
  remakeDialog.value = true
}

async function submitRemake() {
  if (!remakeForm.production_order_id || !remakeForm.process_id || !remakeForm.employee_id) {
    ElMessage.warning('请选择生产单、工序与员工')
    return
  }
  if (!remakeForm.qty || remakeForm.qty <= 0) {
    ElMessage.warning('数量必须大于 0')
    return
  }
  saving.value = true
  try {
    const body: any = {
      production_order_id: remakeForm.production_order_id,
      process_id: remakeForm.process_id,
      employee_id: remakeForm.employee_id,
      qty: remakeForm.qty,
    }
    if (remakeForm.remark) body.remark = remakeForm.remark
    await reportingApi.remake(body)
    ElMessage.success('补做报工已提交')
    remakeDialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

onMounted(async () => {
  try {
    const [o, p, e] = await Promise.all([
      productionApi.list({ page: 1, page_size: 500, status: 'CONFIRMED' }),
      masterApi.all('processes'),
      masterApi.all('employees'),
    ])
    orders.value = o.items
    processes.value = p
    employees.value = e
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
