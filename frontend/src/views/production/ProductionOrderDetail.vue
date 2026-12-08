<template>
  <div class="page-card" v-loading="loading">
    <div class="toolbar">
      <el-button :icon="ArrowLeft" @click="goBack">返回</el-button>
      <div class="spacer" />
      <el-button v-if="canConfirm" type="success" @click="doConfirm">确认</el-button>
      <el-button v-if="canClose" type="warning" @click="doClose">关闭</el-button>
      <el-button v-if="canCancel" type="danger" @click="doCancel">取消</el-button>
    </div>

    <el-descriptions :column="3" border title="生产单信息">
      <el-descriptions-item label="单号">{{ order.order_no || '-' }}</el-descriptions-item>
      <el-descriptions-item label="款号">{{ order.style_no || '-' }}</el-descriptions-item>
      <el-descriptions-item label="款式">{{ order.style_name || '-' }}</el-descriptions-item>
      <el-descriptions-item label="客户">{{ order.customer_name || '-' }}</el-descriptions-item>
      <el-descriptions-item label="状态">
        <el-tag :type="statusType(order.status)" size="small">{{ statusText(order.status) }}</el-tag>
      </el-descriptions-item>
      <el-descriptions-item label="计划数量">{{ order.plan_qty ?? '-' }}</el-descriptions-item>
      <el-descriptions-item label="计划开始">{{ order.plan_start_date || '-' }}</el-descriptions-item>
      <el-descriptions-item label="计划结束">{{ order.plan_end_date || '-' }}</el-descriptions-item>
      <el-descriptions-item label="备注">{{ order.remark || '-' }}</el-descriptions-item>
    </el-descriptions>

    <h3 style="margin: 18px 0 8px">规格矩阵</h3>
    <el-table :data="order.specs || []" border stripe>
      <el-table-column prop="color_name" label="颜色" min-width="140" />
      <el-table-column prop="size_name" label="尺码" min-width="140" />
      <el-table-column prop="plan_qty" label="计划数量" width="120" />
      <template #empty><el-empty description="暂无规格" /></template>
    </el-table>

    <h3 style="margin: 18px 0 8px">签发报工码</h3>
    <div class="toolbar">
      <el-select v-model="processId" filterable placeholder="选择工序" style="width: 240px">
        <el-option
          v-for="p in processes"
          :key="p.id"
          :label="`${p.code || ''} ${p.name}`"
          :value="p.id"
        />
      </el-select>
      <el-button
        v-if="auth.has('manage_production')"
        type="primary"
        :disabled="order.status !== 'CONFIRMED'"
        :loading="issuing"
        @click="issue"
      >生成报工码</el-button>
      <span v-if="order.status !== 'CONFIRMED'" class="muted">仅已确认的生产单可签发报工码</span>
    </div>

    <el-alert
      v-if="currentCode"
      type="success"
      :closable="false"
      style="margin-bottom: 10px"
    >
      <template #title>
        <span class="code-text">{{ currentCode }}</span>
        <el-button size="small" text type="primary" style="margin-left: 10px" @click="copy(currentCode)">
          复制
        </el-button>
      </template>
    </el-alert>

    <el-table v-if="issued.length" :data="issued" border size="small">
      <el-table-column prop="code" label="报工码" min-width="180" />
      <el-table-column prop="process_name" label="工序" min-width="140" />
      <el-table-column label="操作" width="100">
        <template #default="{ row }">
          <el-button size="small" text type="primary" @click="copy(row.code)">复制</el-button>
        </template>
      </el-table-column>
    </el-table>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { ArrowLeft } from '@element-plus/icons-vue'
import { masterApi, productionApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const route = useRoute()
const router = useRouter()
const id = route.params.id as string

const loading = ref(false)
const issuing = ref(false)
const order = ref<any>({})
const processes = ref<any[]>([])
const processId = ref('')
const currentCode = ref('')
const issued = ref<any[]>([])

const canConfirm = computed(() => auth.has('manage_production') && order.value.status === 'DRAFT')
const canClose = computed(() => auth.has('manage_production') && order.value.status === 'CONFIRMED')
const canCancel = computed(
  () => auth.has('manage_production') && ['DRAFT', 'CONFIRMED'].includes(order.value.status),
)

function statusText(s: string): any {
  return ({ DRAFT: '草稿', CONFIRMED: '已确认', CLOSED: '已关闭', CANCELLED: '已取消' } as any)[s] || s
}
function statusType(s: string): any {
  return ({ DRAFT: 'info', CONFIRMED: 'warning', CLOSED: 'success', CANCELLED: 'danger' } as any)[s] || 'info'
}

async function load() {
  loading.value = true
  try {
    order.value = await productionApi.get(id)
  } finally {
    loading.value = false
  }
}

function goBack() {
  router.push({ name: 'production-orders' })
}

async function doConfirm() {
  try {
    await ElMessageBox.confirm(`确认生产单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await productionApi.confirm(id)
  ElMessage.success('已确认')
}

async function doClose() {
  try {
    await ElMessageBox.confirm(`关闭生产单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await productionApi.close(id)
  ElMessage.success('已关闭')
}

async function doCancel() {
  try {
    await ElMessageBox.confirm(`取消生产单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await productionApi.cancel(id)
  ElMessage.success('已取消')
}

async function issue() {
  if (!processId.value) {
    ElMessage.warning('请选择工序')
    return
  }
  issuing.value = true
  try {
    const r = await productionApi.issueReportCode(id, processId.value)
    currentCode.value = r.code
    const p = processes.value.find((x) => x.id === processId.value)
    issued.value.unshift({ code: r.code, process_name: p ? p.name : processId.value })
    ElMessage.success('报工码已生成')
  } finally {
    issuing.value = false
  }
}

async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    ElMessage.success('已复制')
  } catch {
    ElMessage.warning('复制失败，请手动复制')
  }
}

onMounted(async () => {
  try {
    processes.value = await masterApi.all('processes')
  } catch {
    /* ignore */
  }
  await load()
})
</script>

<style scoped>
.code-text {
  font-size: 20px;
  font-weight: 700;
  letter-spacing: 2px;
  font-family: monospace;
}
</style>
