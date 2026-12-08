<template>
  <div class="page-card">
    <div class="toolbar">
      <el-button :icon="Back" @click="back">返回</el-button>
      <div class="spacer" />
      <el-button
        v-if="data && data.status === 'LOCKED' && auth.has('manage_wage_settlement')"
        type="primary"
        :icon="Plus"
        @click="openSupplement"
      >
        补差
      </el-button>
    </div>

    <div v-loading="loading">
      <el-descriptions title="结算单信息" :column="3" border>
        <el-descriptions-item label="结算单号">{{ data?.settlement_no || '-' }}</el-descriptions-item>
        <el-descriptions-item label="月份">{{ data?.month || '-' }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag :type="data?.status === 'LOCKED' ? 'success' : 'warning'" size="small">
            {{ statusLabel(data?.status) }}
          </el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="总金额">
          <span class="money">￥{{ data?.total_amount ?? '-' }}</span>
        </el-descriptions-item>
        <el-descriptions-item label="生成时间">{{ fmt(data?.generated_at) }}</el-descriptions-item>
        <el-descriptions-item label="锁定时间">{{ fmt(data?.locked_at) }}</el-descriptions-item>
      </el-descriptions>
    </div>

    <h3 class="section-title">结算明细</h3>
    <el-table :data="data?.items || []" v-loading="loading" border stripe>
      <el-table-column label="员工" min-width="140">
        <template #default="{ row }">{{ row.employee_name }}</template>
      </el-table-column>
      <el-table-column label="工序" min-width="160">
        <template #default="{ row }">{{ row.process_name }}</template>
      </el-table-column>
      <el-table-column label="计件数量" width="120">
        <template #default="{ row }">{{ row.ok_qty }}</template>
      </el-table-column>
      <el-table-column label="单价" min-width="110">
        <template #default="{ row }">
          <span class="money">￥{{ row.rate_amount }}</span>
        </template>
      </el-table-column>
      <el-table-column label="金额" min-width="120">
        <template #default="{ row }">
          <span class="money">￥{{ row.amount }}</span>
        </template>
      </el-table-column>
      <template #empty><el-empty description="暂无明细" /></template>
    </el-table>

    <h3 class="section-title">补差记录</h3>
    <el-table :data="data?.supplements || []" border stripe>
      <el-table-column label="员工" min-width="140">
        <template #default="{ row }">{{ row.employee_name }}</template>
      </el-table-column>
      <el-table-column label="金额" min-width="120">
        <template #default="{ row }">
          <span class="money">￥{{ row.amount }}</span>
        </template>
      </el-table-column>
      <el-table-column label="原因" min-width="200">
        <template #default="{ row }">{{ row.reason }}</template>
      </el-table-column>
      <el-table-column label="时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <template #empty><el-empty description="暂无补差" /></template>
    </el-table>

    <el-dialog v-model="dialog" title="新增补差" width="520px">
      <el-form :model="form" label-width="90px">
        <el-form-item label="员工" required>
          <el-select v-model="form.employee_id" filterable style="width: 100%" placeholder="选择员工">
            <el-option
              v-for="e in employees"
              :key="e.id"
              :label="`${e.employee_no} ${e.name}`"
              :value="e.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="金额" required>
          <el-input v-model="form.amount" placeholder="如 100.00（负数表示扣减）" />
        </el-form-item>
        <el-form-item label="原因" required>
          <el-input v-model="form.reason" type="textarea" :rows="3" placeholder="补差原因" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import { Back, Plus } from '@element-plus/icons-vue'
import { masterApi, wageApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const route = useRoute()
const router = useRouter()

const id = String(route.params.id || '')
const data = ref<any>(null)
const loading = ref(false)

const dialog = ref(false)
const saving = ref(false)
const employees = ref<any[]>([])
const form = reactive<any>({ employee_id: null, amount: '', reason: '' })

function fmt(v: any) {
  if (!v) return '-'
  return new Date(v).toLocaleString('zh-CN', { hour12: false })
}
function statusLabel(s: string) {
  return s === 'PENDING_REVIEW' ? '待审核' : s === 'LOCKED' ? '已锁定' : s || '-'
}

async function load() {
  loading.value = true
  try {
    data.value = await wageApi.getSettlement(id)
  } finally {
    loading.value = false
  }
}

function back() {
  router.push({ name: 'wage-settlements' })
}

async function openSupplement() {
  form.employee_id = null
  form.amount = ''
  form.reason = ''
  try {
    if (!employees.value.length) employees.value = await masterApi.all('employees')
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.employee_id) {
    ElMessage.warning('请选择员工')
    return
  }
  if (form.amount === '' || form.amount === null) {
    ElMessage.warning('请输入金额')
    return
  }
  if (!form.reason || !form.reason.trim()) {
    ElMessage.warning('请输入补差原因')
    return
  }
  saving.value = true
  try {
    await wageApi.addSupplement(id, {
      employee_id: form.employee_id,
      amount: form.amount,
      reason: form.reason.trim(),
    })
    ElMessage.success('已补差')
    dialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

onMounted(load)
</script>

<style scoped>
.section-title {
  margin: 20px 0 12px;
  font-size: 15px;
}
</style>
