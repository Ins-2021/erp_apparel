<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">月度工资结算</h2>
      <el-button v-if="canWrite" type="primary" @click="openGenerate">
        <el-icon><Plus /></el-icon>&nbsp;生成结算
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="settlement_no" label="结算单号" width="160" />
      <el-table-column prop="month" label="月份" width="120" />
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="row.status === 'LOCKED' ? 'success' : 'warning'" size="small">
            {{ STATUS_LABELS[row.status] || row.status }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="total_amount" label="总金额" width="130" class-name="num" />
      <el-table-column prop="item_count" label="明细数" width="100" class-name="num" />
      <el-table-column label="生成时间" width="170">
        <template #default="{ row }">{{ fmtDateTime(row.generated_at) }}</template>
      </el-table-column>
      <el-table-column label="锁定时间" width="170">
        <template #default="{ row }">{{ fmtDateTime(row.locked_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="200" fixed="right">
        <template #default="{ row }">
          <el-button link type="primary" @click="openDetail(row)">详情</el-button>
          <el-button v-if="canWrite && row.status === 'PENDING_REVIEW'" link type="success" @click="lock(row)">
            锁定
          </el-button>
          <el-button v-if="canWrite && row.status === 'LOCKED'" link type="warning" @click="openSupplement(row)">
            补差
          </el-button>
        </template>
      </el-table-column>
      <template #empty><span class="muted">暂无数据</span></template>
    </el-table>

    <div class="pager">
      <el-pagination
        layout="total, prev, pager, next"
        :total="total"
        :page-size="query.page_size"
        :current-page="query.page"
        @current-change="load"
      />
    </div>

    <!-- 生成结算 -->
    <el-dialog v-model="generateDialog" title="生成结算" width="420px">
      <el-form label-width="90px">
        <el-form-item label="结算月份" required>
          <el-date-picker
            v-model="generateForm.month"
            type="month"
            value-format="YYYY-MM"
            placeholder="选择已结束的月份"
            style="width: 100%"
          />
        </el-form-item>
      </el-form>
      <div class="muted" style="font-size: 12px">仅可结算已结束的自然月；如该月存在待审核报工或缺少单价，将无法生成。</div>
      <template #footer>
        <el-button @click="generateDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doGenerate">生成</el-button>
      </template>
    </el-dialog>

    <!-- 详情 -->
    <el-dialog v-model="detailDialog" title="结算详情" width="760px">
      <el-descriptions :column="3" border size="small" style="margin-bottom: 12px">
        <el-descriptions-item label="结算单号">{{ detail.settlement_no }}</el-descriptions-item>
        <el-descriptions-item label="月份">{{ detail.month }}</el-descriptions-item>
        <el-descriptions-item label="状态">{{ STATUS_LABELS[detail.status] || detail.status }}</el-descriptions-item>
        <el-descriptions-item label="总金额">{{ detail.total_amount }}</el-descriptions-item>
        <el-descriptions-item label="明细数">{{ detail.item_count }}</el-descriptions-item>
        <el-descriptions-item label="版本">{{ detail.version }}</el-descriptions-item>
      </el-descriptions>

      <div class="page-title" style="font-size: 14px; margin-bottom: 6px">工资明细</div>
      <el-table :data="detail.items || []" border stripe size="small" max-height="320">
        <el-table-column prop="employee_name_snapshot" label="员工" min-width="100" />
        <el-table-column prop="style_no_snapshot" label="款号" min-width="100" />
        <el-table-column prop="process_name_snapshot" label="工序" min-width="100" />
        <el-table-column prop="ok_qty" label="合格数" width="90" class-name="num" />
        <el-table-column prop="rate_amount" label="单价" width="100" class-name="num" />
        <el-table-column prop="amount" label="金额" width="110" class-name="num" />
        <template #empty><span class="muted">暂无明细</span></template>
      </el-table>

      <template v-if="detail.supplements?.length">
        <div class="page-title" style="font-size: 14px; margin: 12px 0 6px">补差记录</div>
        <el-table :data="detail.supplements" border stripe size="small">
          <el-table-column prop="employee_name_snapshot" label="员工" min-width="100" />
          <el-table-column prop="amount" label="金额" width="110" class-name="num" />
          <el-table-column prop="reason" label="原因" min-width="140" />
          <template #empty><span class="muted">暂无记录</span></template>
        </el-table>
      </template>
    </el-dialog>

    <!-- 补差 -->
    <el-dialog v-model="supplementDialog" title="登记补差" width="440px">
      <el-form label-width="90px">
        <el-form-item label="员工" required>
          <el-select v-model="supplementForm.employee_id" filterable placeholder="选择员工" style="width: 100%">
            <el-option v-for="e in employees" :key="e.id" :label="`${e.employee_no} ${e.name}`" :value="e.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="金额" required>
          <el-input v-model="supplementForm.amount" placeholder="正数为补发，负数为扣回，不可为 0" />
        </el-form-item>
        <el-form-item label="原因" required>
          <el-input v-model="supplementForm.reason" type="textarea" placeholder="必填" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="supplementDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doSupplement">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { employeeApi, wageApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('wage_manage'))

const STATUS_LABELS: Record<string, string> = {
  PENDING_REVIEW: '待审核',
  LOCKED: '已锁定',
}

const rows = ref<any[]>([])
const employees = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20 })

const generateDialog = ref(false)
const detailDialog = ref(false)
const supplementDialog = ref(false)
const saving = ref(false)
const current = ref<any>(null)
const generateForm = reactive<any>({ month: '' })
const detail = reactive<any>({ items: [], supplements: [] })
const supplementForm = reactive<any>({ employee_id: undefined, amount: '', reason: '' })

function fmtDateTime(v?: string) {
  return v ? v.replace('T', ' ').slice(0, 19) : '—'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await wageApi.settlements(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadEmployees() {
  try {
    const res = await employeeApi.list({ page: 1, page_size: 200 })
    employees.value = res.items
  } catch {
    employees.value = []
  }
}

function openGenerate() {
  generateForm.month = ''
  generateDialog.value = true
}

async function doGenerate() {
  if (!generateForm.month) {
    ElMessage.warning('请选择结算月份')
    return
  }
  saving.value = true
  try {
    await wageApi.generate(generateForm.month)
    ElMessage.success('已生成结算单')
    generateDialog.value = false
    await load(1)
  } catch {
    /* 错误信息已由请求拦截器提示 */
  } finally {
    saving.value = false
  }
}

async function openDetail(row: any) {
  const d = await wageApi.settlement(row.id)
  Object.assign(detail, d)
  detailDialog.value = true
}

async function lock(row: any) {
  await ElMessageBox.confirm(`确定锁定结算单「${row.settlement_no}」？锁定后不可再修改。`, '提示', {
    type: 'warning',
  })
  const d = await wageApi.lock(row.id, row.version)
  Object.assign(detail, d)
  ElMessage.success('已锁定')
  await load()
}

function openSupplement(row: any) {
  current.value = row
  Object.assign(supplementForm, { employee_id: undefined, amount: '', reason: '' })
  supplementDialog.value = true
}

async function doSupplement() {
  if (!supplementForm.employee_id) {
    ElMessage.warning('请选择员工')
    return
  }
  const amount = String(supplementForm.amount).trim()
  if (!amount || Number(amount) === 0) {
    ElMessage.warning('补差金额不能为 0')
    return
  }
  if (!supplementForm.reason?.trim()) {
    ElMessage.warning('补差必须填写原因')
    return
  }
  saving.value = true
  try {
    await wageApi.addSupplement(current.value.id, {
      employee_id: supplementForm.employee_id,
      amount,
      reason: supplementForm.reason.trim(),
    })
    ElMessage.success('已登记补差')
    supplementDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

load(1)
loadEmployees()
</script>
