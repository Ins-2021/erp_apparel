<template>
  <div class="page-card" v-loading="loading">
    <div class="toolbar">
      <el-button :icon="ArrowLeft" @click="goBack">返回</el-button>
      <div class="spacer" />
      <el-button v-if="canConfirm" type="success" @click="doConfirm">确认</el-button>
      <el-button v-if="canClose" type="warning" @click="doClose">关闭</el-button>
      <el-button v-if="canCancel" type="danger" @click="doCancel">取消</el-button>
    </div>

    <el-descriptions :column="3" border title="销售单信息">
      <el-descriptions-item label="销售单号">{{ order.order_no || '-' }}</el-descriptions-item>
      <el-descriptions-item label="客户">{{ order.customer_name || '-' }}</el-descriptions-item>
      <el-descriptions-item label="状态">
        <el-tag :type="statusType(order.status)" size="small">{{ statusText(order.status) }}</el-tag>
      </el-descriptions-item>
      <el-descriptions-item label="备注">{{ order.remark || '-' }}</el-descriptions-item>
      <el-descriptions-item label="创建时间">{{ fmt(order.created_at) }}</el-descriptions-item>
      <el-descriptions-item label="更新时间">{{ fmt(order.updated_at) }}</el-descriptions-item>
    </el-descriptions>

    <h3 style="margin: 18px 0 8px">销售明细</h3>
    <el-table :data="order.lines || []" border stripe>
      <el-table-column prop="style_no" label="款号" min-width="120" />
      <el-table-column prop="style_name" label="款式" min-width="150" />
      <el-table-column prop="color_name" label="颜色" width="110" />
      <el-table-column prop="size_name" label="尺码" width="100" />
      <el-table-column prop="demand_qty" label="需求数量" width="110" />
      <el-table-column label="单价" width="110">
        <template #default="{ row }">￥{{ row.unit_price }}</template>
      </el-table-column>
      <el-table-column prop="shipped_qty" label="已发数量" width="110" />
      <template #empty><el-empty description="暂无明细" /></template>
    </el-table>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { ArrowLeft } from '@element-plus/icons-vue'
import { salesApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const route = useRoute()
const router = useRouter()
const id = route.params.id as string

const loading = ref(false)
const order = ref<any>({})

const canConfirm = computed(() => auth.has('manage_sales') && order.value.status === 'DRAFT')
const canClose = computed(() => auth.has('manage_sales') && order.value.status === 'CONFIRMED')
const canCancel = computed(
  () => auth.has('manage_sales') && ['DRAFT', 'CONFIRMED'].includes(order.value.status),
)

function statusText(s: string): any {
  return ({ DRAFT: '草稿', CONFIRMED: '已确认', CLOSED: '已关闭', CANCELLED: '已取消' } as any)[s] || s
}
function statusType(s: string): any {
  return ({ DRAFT: 'info', CONFIRMED: 'warning', CLOSED: 'success', CANCELLED: 'danger' } as any)[s] || 'info'
}
function fmt(v: any) {
  if (!v) return '-'
  return new Date(v).toLocaleString('zh-CN', { hour12: false })
}

async function load() {
  loading.value = true
  try {
    order.value = await salesApi.getOrder(id)
  } finally {
    loading.value = false
  }
}

function goBack() {
  router.push({ name: 'sales-orders' })
}

async function doConfirm() {
  try {
    await ElMessageBox.confirm(`确认销售单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await salesApi.confirmOrder(id)
  ElMessage.success('已确认')
}

async function doClose() {
  try {
    await ElMessageBox.confirm(`关闭销售单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await salesApi.closeOrder(id)
  ElMessage.success('已关闭')
}

async function doCancel() {
  try {
    await ElMessageBox.confirm(`取消销售单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await salesApi.cancelOrder(id)
  ElMessage.success('已取消')
}

onMounted(load)
</script>
