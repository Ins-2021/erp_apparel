<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索配货单号/销售单号"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 160px" @change="reload">
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已确认" value="CONFIRMED" />
        <el-option label="已取消" value="CANCELLED" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_sales')" type="primary" :icon="Plus" @click="openCreate">
        新增配货
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="allocation_no" label="配货单号" min-width="150" />
      <el-table-column label="关联销售单" min-width="150">
        <template #default="{ row }">{{ row.order_no }}</template>
      </el-table-column>
      <el-table-column prop="customer_name" label="客户" min-width="140" />
      <el-table-column prop="warehouse_name" label="仓库" min-width="120" />
      <el-table-column label="状态" width="100">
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
            v-if="row.status === 'DRAFT' && auth.has('manage_sales')"
            size="small"
            type="success"
            @click="confirm(row)"
          >确认</el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_sales')"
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

    <el-dialog v-model="dialog" title="新增配货单" width="860px" top="6vh">
      <el-form :model="form" label-width="100px">
        <el-form-item label="销售单" required>
          <el-select
            v-model="form.sales_order_id"
            filterable
            style="width: 100%"
            placeholder="选择已确认的销售单"
            @change="onOrderChange"
          >
            <el-option
              v-for="o in orders"
              :key="o.id"
              :label="`${o.order_no} ${o.customer_name}`"
              :value="o.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="配货仓库" required>
          <el-select v-model="form.warehouse_id" filterable style="width: 100%" placeholder="选择仓库">
            <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>配货明细</b>
        <el-button size="small" :icon="Plus" :disabled="!form.sales_order_id" @click="addLine">
          添加明细
        </el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="销售单行" min-width="280">
          <template #default="{ row }">
            <el-select v-model="row.sales_order_line_id" filterable style="width: 100%" placeholder="选择销售单行">
              <el-option
                v-for="l in orderLines"
                :key="l.id"
                :label="`${l.style_no || ''} ${l.style_name || ''} ${l.color_name || ''} ${l.size_name || ''}（需求 ${l.demand_qty}，已发 ${l.shipped_qty}）`"
                :value="l.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="配货数量" width="150">
          <template #default="{ row }">
            <el-input v-model="row.allocated_qty" placeholder="数量" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请先选择销售单再添加明细" /></template>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>

    <el-drawer v-model="drawer" title="配货单详情" size="640px">
      <el-descriptions :column="2" border v-if="current">
        <el-descriptions-item label="配货单号">{{ current.allocation_no }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag :type="statusType(current.status)" size="small">{{ statusLabel(current.status) }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="关联销售单">{{ current.order_no }}</el-descriptions-item>
        <el-descriptions-item label="客户">{{ current.customer_name }}</el-descriptions-item>
        <el-descriptions-item label="仓库">{{ current.warehouse_name }}</el-descriptions-item>
        <el-descriptions-item label="备注">{{ current.remark || '-' }}</el-descriptions-item>
        <el-descriptions-item label="创建时间">{{ fmt(current.created_at) }}</el-descriptions-item>
        <el-descriptions-item label="确认时间">{{ fmt(current.confirmed_at) }}</el-descriptions-item>
      </el-descriptions>
      <h3 class="section-title">明细</h3>
      <el-table :data="current?.lines || []" border stripe>
        <el-table-column prop="style_no" label="款号" min-width="110" />
        <el-table-column prop="style_name" label="款式" min-width="130" />
        <el-table-column prop="color_name" label="颜色" width="100" />
        <el-table-column prop="size_name" label="尺码" width="90" />
        <el-table-column prop="allocated_qty" label="配货数量" width="110" />
        <template #empty><el-empty description="暂无明细" /></template>
      </el-table>
    </el-drawer>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search, Refresh } from '@element-plus/icons-vue'
import { masterApi, salesApi } from '@/api'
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
  sales_order_id: null,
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
  return s === 'DRAFT' ? '草稿' : s === 'CONFIRMED' ? '已确认' : s === 'CANCELLED' ? '已取消' : s
}
function statusType(s: string) {
  return s === 'CONFIRMED' ? 'success' : s === 'CANCELLED' ? 'danger' : 'info'
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await salesApi.allocations({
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
  form.lines.push({ sales_order_line_id: null, allocated_qty: '' })
}

async function onOrderChange(id: string) {
  form.lines = []
  orderLines.value = []
  if (!id) return
  try {
    const d = await salesApi.getOrder(id)
    orderLines.value = d.lines || []
    if (!form.lines.length && orderLines.value.length) addLine()
  } catch {
    /* ignore */
  }
}

async function openCreate() {
  form.sales_order_id = null
  form.warehouse_id = null
  form.remark = ''
  form.lines = []
  orderLines.value = []
  try {
    if (!warehouses.value.length) warehouses.value = await masterApi.all('warehouses')
    const r = await salesApi.orders({ page: 1, page_size: 200, status: 'CONFIRMED' })
    orders.value = r.items || []
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.sales_order_id) {
    ElMessage.warning('请选择销售单')
    return
  }
  if (!form.warehouse_id) {
    ElMessage.warning('请选择配货仓库')
    return
  }
  const lines = (form.lines || [])
    .filter((l: any) => l.sales_order_line_id)
    .map((l: any) => ({ sales_order_line_id: l.sales_order_line_id, allocated_qty: l.allocated_qty }))
  if (!lines.length) {
    ElMessage.warning('请至少录入一条配货明细')
    return
  }
  for (const l of lines) {
    if (Number(l.allocated_qty) <= 0) {
      ElMessage.warning('配货数量必须大于 0')
      return
    }
  }
  saving.value = true
  try {
    await salesApi.createAllocation({
      sales_order_id: form.sales_order_id,
      warehouse_id: form.warehouse_id,
      remark: form.remark || undefined,
      lines,
    })
    ElMessage.success('已创建配货单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

async function detail(row: any) {
  current.value = await salesApi.getAllocation(row.id)
  drawer.value = true
}

async function confirm(row: any) {
  try {
    await ElMessageBox.confirm(`确认配货单 ${row.allocation_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await salesApi.confirmAllocation(row.id)
  ElMessage.success('已确认')
  await reload()
}

async function cancel(row: any) {
  try {
    await ElMessageBox.confirm(`取消配货单 ${row.allocation_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await salesApi.cancelAllocation(row.id)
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
