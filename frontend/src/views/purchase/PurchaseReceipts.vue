<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索收货单号/采购单号"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 160px" @change="reload">
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已过账" value="POSTED" />
        <el-option label="已取消" value="CANCELLED" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_purchase')" type="primary" :icon="Plus" @click="openCreate">
        新增收货
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="receipt_no" label="收货单号" min-width="150" />
      <el-table-column label="关联采购单" min-width="150">
        <template #default="{ row }">{{ row.order_no }}</template>
      </el-table-column>
      <el-table-column prop="warehouse_name" label="仓库" min-width="120" />
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusLabel(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="220" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="detail(row)">查看</el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_purchase')"
            size="small"
            type="primary"
            @click="post(row)"
          >过账</el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_purchase')"
            size="small"
            type="danger"
            @click="cancel(row)"
          >取消</el-button>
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

    <el-dialog v-model="dialog" title="新增采购收货" width="820px" top="6vh">
      <el-form :model="form" label-width="100px">
        <el-form-item label="采购单" required>
          <el-select
            v-model="form.purchase_order_id"
            filterable
            style="width: 100%"
            placeholder="选择已确认的采购单"
            @change="onOrderChange"
          >
            <el-option
              v-for="o in orders"
              :key="o.id"
              :label="`${o.order_no} ${o.supplier_name}`"
              :value="o.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="收货仓库" required>
          <el-select v-model="form.warehouse_id" filterable style="width: 100%" placeholder="选择仓库">
            <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>收货明细</b>
        <el-button size="small" :icon="Plus" :disabled="!form.purchase_order_id" @click="addLine">
          添加明细
        </el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="采购单行" min-width="260">
          <template #default="{ row }">
            <el-select v-model="row.purchase_order_line_id" filterable style="width: 100%" placeholder="选择采购单行">
              <el-option
                v-for="l in orderLines"
                :key="l.id"
                :label="`${l.material_code || ''} ${l.material_name || ''}（订购 ${l.order_qty}，已收 ${l.received_qty}）`"
                :value="l.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="收货数量" width="150">
          <template #default="{ row }">
            <el-input v-model="row.qty" placeholder="数量" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请先选择采购单再添加明细" /></template>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>

    <el-drawer v-model="drawer" title="采购收货单详情" size="640px">
      <el-descriptions :column="2" border v-if="current">
        <el-descriptions-item label="收货单号">{{ current.receipt_no }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag :type="statusType(current.status)" size="small">{{ statusLabel(current.status) }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="关联采购单">{{ current.order_no }}</el-descriptions-item>
        <el-descriptions-item label="仓库">{{ current.warehouse_name }}</el-descriptions-item>
        <el-descriptions-item label="备注" :span="2">{{ current.remark || '-' }}</el-descriptions-item>
        <el-descriptions-item label="创建时间">{{ fmt(current.created_at) }}</el-descriptions-item>
        <el-descriptions-item label="过账时间">{{ fmt(current.posted_at) }}</el-descriptions-item>
      </el-descriptions>
      <h3 class="section-title">明细</h3>
      <el-table :data="current?.lines || []" border stripe>
        <el-table-column prop="material_code" label="物料编号" min-width="130" />
        <el-table-column prop="material_name" label="物料名称" min-width="150" />
        <el-table-column label="收货数量" width="120">
          <template #default="{ row }">{{ row.qty }}</template>
        </el-table-column>
        <template #empty><el-empty description="暂无明细" /></template>
      </el-table>
    </el-drawer>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search, Refresh } from '@element-plus/icons-vue'
import { masterApi, purchaseApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const status = ref('')
const loading = ref(false)

const warehouses = ref<any[]>([])
const orders = ref<any[]>([])
const orderLines = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  purchase_order_id: null,
  warehouse_id: null,
  remark: '',
  lines: [] as any[],
})

const drawer = ref(false)
const current = ref<any>(null)

function fmt(v: any) {
  if (!v) return '-'
  return new Date(v).toLocaleString('zh-CN', { hour12: false })
}
function statusLabel(s: string) {
  return s === 'DRAFT' ? '草稿' : s === 'POSTED' ? '已过账' : s === 'CANCELLED' ? '已取消' : s
}
function statusType(s: string) {
  return s === 'POSTED' ? 'success' : s === 'CANCELLED' ? 'danger' : 'info'
}

function newIdempotencyKey(): string {
  const c: any = window.crypto || (globalThis as any).crypto
  const key = c && typeof c.randomUUID === 'function' ? c.randomUUID() : ''
  return key || `pr-${Date.now()}-${Math.random().toString(16).slice(2)}`
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await purchaseApi.receipts({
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

function addLine() {
  form.lines.push({ purchase_order_line_id: null, qty: '' })
}

async function onOrderChange(id: string) {
  form.lines = []
  orderLines.value = []
  if (!id) return
  try {
    const d = await purchaseApi.getOrder(id)
    orderLines.value = d.lines || []
    for (const l of orderLines.value) {
      const remain = Math.max(0, Number(l.order_qty || 0) - Number(l.received_qty || 0))
      form.lines.push({ purchase_order_line_id: l.id, qty: String(remain) })
    }
  } catch {
    /* ignore */
  }
}

async function openCreate() {
  form.purchase_order_id = null
  form.warehouse_id = null
  form.remark = ''
  form.lines = []
  orderLines.value = []
  try {
    if (!warehouses.value.length) warehouses.value = await masterApi.all('warehouses')
    const r = await purchaseApi.orders({ page: 1, page_size: 200, status: 'CONFIRMED' })
    orders.value = r.items || []
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.purchase_order_id) {
    ElMessage.warning('请选择采购单')
    return
  }
  if (!form.warehouse_id) {
    ElMessage.warning('请选择收货仓库')
    return
  }
  const lines = (form.lines || [])
    .filter((l: any) => l.purchase_order_line_id)
    .map((l: any) => ({ purchase_order_line_id: l.purchase_order_line_id, qty: l.qty }))
  if (!lines.length) {
    ElMessage.warning('请至少录入一条收货明细')
    return
  }
  for (const l of lines) {
    if (Number(l.qty) <= 0) {
      ElMessage.warning('收货数量必须大于 0')
      return
    }
  }
  saving.value = true
  try {
    await purchaseApi.createReceipt({
      purchase_order_id: form.purchase_order_id,
      warehouse_id: form.warehouse_id,
      remark: form.remark || undefined,
      idempotency_key: newIdempotencyKey(),
      lines,
    })
    ElMessage.success('已创建收货单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

async function detail(row: any) {
  current.value = await purchaseApi.getReceipt(row.id)
  drawer.value = true
}

async function post(row: any) {
  try {
    await ElMessageBox.confirm(`确认过账收货单 ${row.receipt_no}？过账后将增加材料库存。`, '提示', {
      type: 'warning',
    })
  } catch {
    return
  }
  await purchaseApi.postReceipt(row.id)
  ElMessage.success('已过账')
  await reload()
}

async function cancel(row: any) {
  try {
    await ElMessageBox.confirm(`确认取消收货单 ${row.receipt_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await purchaseApi.cancelReceipt(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    warehouses.value = await masterApi.all('warehouses')
  } catch {
    /* ignore */
  }
  await reload()
})
</script>

<style scoped>
.line-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin: 8px 0 10px;
}
.section-title {
  margin: 20px 0 12px;
  font-size: 15px;
}
</style>
