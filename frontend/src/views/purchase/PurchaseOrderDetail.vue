<template>
  <div class="page-card" v-loading="loading">
    <div class="toolbar">
      <el-button :icon="ArrowLeft" @click="goBack">返回</el-button>
      <div class="spacer" />
      <el-button v-if="canConfirm" type="success" @click="doConfirm">确认</el-button>
      <el-button v-if="canClose" type="warning" @click="doClose">关闭</el-button>
      <el-button v-if="canCancel" type="danger" @click="doCancel">取消</el-button>
    </div>

    <el-descriptions :column="3" border title="采购单信息">
      <el-descriptions-item label="采购单号">{{ order.order_no || '-' }}</el-descriptions-item>
      <el-descriptions-item label="供应商">{{ order.supplier_name || '-' }}</el-descriptions-item>
      <el-descriptions-item label="状态">
        <el-tag :type="statusType(order.status)" size="small">{{ statusText(order.status) }}</el-tag>
      </el-descriptions-item>
      <el-descriptions-item label="备注">{{ order.remark || '-' }}</el-descriptions-item>
      <el-descriptions-item label="创建时间">{{ fmt(order.created_at) }}</el-descriptions-item>
      <el-descriptions-item label="更新时间">{{ fmt(order.updated_at) }}</el-descriptions-item>
    </el-descriptions>

    <h3 style="margin: 18px 0 8px">采购明细</h3>
    <el-table :data="order.lines || []" border stripe>
      <el-table-column prop="material_code" label="物料编号" min-width="140" />
      <el-table-column prop="material_name" label="物料名称" min-width="160" />
      <el-table-column prop="order_qty" label="订购数量" width="120" />
      <el-table-column label="单价" width="120">
        <template #default="{ row }">￥{{ row.unit_price }}</template>
      </el-table-column>
      <el-table-column prop="received_qty" label="已收数量" width="120" />
      <el-table-column label="金额" width="130">
        <template #default="{ row }">￥{{ amount(row) }}</template>
      </el-table-column>
      <template #empty><el-empty description="暂无明细" /></template>
    </el-table>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { ArrowLeft } from '@element-plus/icons-vue'
import { purchaseApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const route = useRoute()
const router = useRouter()
const id = route.params.id as string

const loading = ref(false)
const order = ref<any>({})

const canConfirm = computed(() => auth.has('manage_purchase') && order.value.status === 'DRAFT')
const canClose = computed(() => auth.has('manage_purchase') && order.value.status === 'CONFIRMED')
const canCancel = computed(
  () => auth.has('manage_purchase') && ['DRAFT', 'CONFIRMED'].includes(order.value.status),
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
function amount(row: any) {
  return (Number(row.order_qty || 0) * Number(row.unit_price || 0)).toFixed(2)
}

async function load() {
  loading.value = true
  try {
    order.value = await purchaseApi.getOrder(id)
  } finally {
    loading.value = false
  }
}

function goBack() {
  router.push({ name: 'purchase-orders' })
}

async function doConfirm() {
  try {
    await ElMessageBox.confirm(`确认采购单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await purchaseApi.confirmOrder(id)
  ElMessage.success('已确认')
}

async function doClose() {
  try {
    await ElMessageBox.confirm(`关闭采购单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await purchaseApi.closeOrder(id)
  ElMessage.success('已关闭')
}

async function doCancel() {
  try {
    await ElMessageBox.confirm(`取消采购单 ${order.value.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  order.value = await purchaseApi.cancelOrder(id)
  ElMessage.success('已取消')
}

onMounted(load)
</script>
