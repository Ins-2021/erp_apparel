<template>
  <div class="worker">
    <header class="wk-header">
      <div>
        <div class="wk-name">{{ auth.displayName }}</div>
        <div class="wk-sub">工人报工 · {{ today }}</div>
      </div>
      <el-button text type="primary" @click="logout">退出</el-button>
    </header>

    <div class="worker-body">
      <el-card shadow="never" class="wk-card">
        <template #header><b>扫码 / 输入报工码</b></template>
        <el-input
          v-model="code"
          size="large"
          placeholder="扫描或输入报工码，如 RCA1B2C3D4E5"
          clearable
          @change="resolve"
        >
          <template #prefix><el-icon><Aim /></el-icon></template>
        </el-input>

        <div class="wk-resolved" v-if="resolved">
          <div class="wk-line"><span>订单号</span><b>{{ resolved.order_no }}</b></div>
          <div class="wk-line"><span>款式</span><b>{{ resolved.style_name }}</b></div>
          <div class="wk-line"><span>工序</span><b>{{ resolved.process_name }}</b></div>
        </div>
        <p v-else class="muted" style="margin: 8px 0 0">请输入报工码以自动带出订单与工序信息</p>
      </el-card>

      <el-card shadow="never" class="wk-card">
        <template #header><b>报工数量</b></template>
        <div class="qty-row">
          <el-button size="large" circle @click="qty > 1 && (qty -= 1)">-</el-button>
          <el-input-number v-model="qty" :min="1" :max="99999" size="large" controls-position="right" style="flex: 1" />
          <el-button size="large" circle @click="qty += 1">+</el-button>
        </div>
        <el-input v-model="remark" placeholder="备注（可选）" style="margin-top: 12px" />
        <el-button
          type="primary"
          size="large"
          style="width: 100%; margin-top: 14px"
          :loading="submitting"
          :disabled="!resolved"
          @click="submit"
        >
          提交报工
        </el-button>
      </el-card>

      <el-card shadow="never" class="wk-card">
        <template #header>
          <div style="display: flex; justify-content: space-between; align-items: center">
            <b>我的报工</b>
            <el-button text :loading="loading" @click="loadMine">刷新</el-button>
          </div>
        </template>
        <div v-if="mine.length === 0" class="muted">暂无报工记录</div>
        <div v-for="r in mine" :key="r.id" class="wk-report">
          <div class="wk-line">
            <b>{{ r.order_no }} · {{ r.process_name }}</b>
            <el-tag size="small" :type="statusType(r.status)">{{ statusText(r.status) }}</el-tag>
          </div>
          <div class="wk-line muted">
            <span>{{ fmt(r.occurred_at) }}</span>
            <span>数量 {{ r.qty }} · 单价 ￥{{ r.rate_amount }}</span>
          </div>
        </div>
      </el-card>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import { reportingApi, productionApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()

const code = ref('')
const resolved = ref<any>(null)
const qty = ref(1)
const remark = ref('')
const submitting = ref(false)
const loading = ref(false)
const mine = ref<any[]>([])

const today = new Date().toLocaleDateString('zh-CN', { timeZone: 'Asia/Shanghai' })

async function resolve() {
  const c = code.value.trim().toUpperCase()
  if (!c) {
    resolved.value = null
    return
  }
  try {
    resolved.value = await productionApi.resolveReportCode(c)
  } catch {
    resolved.value = null
  }
}

async function submit() {
  if (!resolved.value) return
  submitting.value = true
  try {
    const idem = (crypto as any).randomUUID ? crypto.randomUUID() : String(Date.now()) + Math.random()
    const body: any = {
      code: code.value.trim().toUpperCase(),
      qty: qty.value,
      idempotency_key: idem,
    }
    if (remark.value) body.remark = remark.value
    await reportingApi.selfReport(body)
    ElMessage.success('报工成功')
    code.value = ''
    resolved.value = null
    qty.value = 1
    remark.value = ''
    await loadMine()
  } finally {
    submitting.value = false
  }
}

async function loadMine() {
  loading.value = true
  try {
    const r = await reportingApi.list({ page: 1, page_size: 20 })
    mine.value = r.items
  } finally {
    loading.value = false
  }
}

function statusText(s: string) {
  return { PENDING_REVIEW: '待审核', REVIEWED: '已审核', SETTLED: '已结算' }[s] || s
}
function statusType(s: string) {
  return ({ PENDING_REVIEW: 'warning', REVIEWED: 'success', SETTLED: 'info' } as any)[s] || ''
}
function fmt(t: string) {
  return new Date(t).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false })
}

async function logout() {
  await auth.logout()
  router.push({ name: 'login' })
}

onMounted(loadMine)
</script>

<style scoped>
.worker {
  min-height: 100vh;
  background: #f5f7fa;
}
.wk-header {
  position: sticky;
  top: 0;
  z-index: 10;
  background: var(--erp-primary);
  color: #fff;
  padding: 14px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-top: calc(14px + env(safe-area-inset-top));
}
.wk-name {
  font-size: 18px;
  font-weight: 700;
}
.wk-sub {
  font-size: 12px;
  opacity: 0.85;
}
.wk-card {
  margin-bottom: 12px;
}
.wk-resolved {
  margin-top: 12px;
  background: #f1f5ff;
  border-radius: 8px;
  padding: 10px 12px;
}
.wk-line {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 3px 0;
}
.qty-row {
  display: flex;
  align-items: center;
  gap: 10px;
}
.wk-report {
  border-bottom: 1px solid #f0f0f0;
  padding: 10px 0;
}
.wk-report:last-child {
  border-bottom: none;
}
</style>
