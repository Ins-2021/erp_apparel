<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索退货单号/客户"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="kind" placeholder="全部类型" clearable style="width: 140px" @change="reload">
        <el-option label="退货" value="RETURN" />
        <el-option label="换货" value="EXCHANGE" />
      </el-select>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 140px" @change="reload">
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已过账" value="POSTED" />
        <el-option label="已取消" value="CANCELLED" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_return')" type="primary" :icon="Plus" @click="openCreate">
        新增退货
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="return_no" label="退货单号" min-width="150" />
      <el-table-column prop="customer_name" label="客户" min-width="140" />
      <el-table-column label="类型" width="90">
        <template #default="{ row }">{{ kindLabel(row.kind) }}</template>
      </el-table-column>
      <el-table-column label="处置" width="100">
        <template #default="{ row }">{{ row.disposition ? dispositionLabel(row.disposition) : '-' }}</template>
      </el-table-column>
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
            v-if="row.status === 'DRAFT' && auth.has('manage_return')"
            size="small"
            type="primary"
            @click="post(row)"
          >过账</el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_return')"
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

    <el-dialog v-model="dialog" title="新增退货单" width="960px" top="5vh">
      <el-form :model="form" label-width="100px">
        <el-row :gutter="12">
          <el-col :span="12">
            <el-form-item label="客户" required>
              <el-select v-model="form.customer_id" filterable style="width: 100%" placeholder="选择客户">
                <el-option v-for="c in customers" :key="c.id" :label="c.name" :value="c.id" />
              </el-select>
            </el-form-item>
          </el-col>
          <el-col :span="12">
            <el-form-item label="退货仓库" required>
              <el-select v-model="form.warehouse_id" filterable style="width: 100%" placeholder="选择仓库">
                <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
              </el-select>
            </el-form-item>
          </el-col>
          <el-col :span="12">
            <el-form-item label="类型" required>
              <el-select v-model="form.kind" style="width: 100%">
                <el-option label="退货" value="RETURN" />
                <el-option label="换货" value="EXCHANGE" />
              </el-select>
            </el-form-item>
          </el-col>
          <el-col :span="12">
            <el-form-item label="关联销售单">
              <el-select
                v-model="form.sales_order_id"
                filterable
                clearable
                style="width: 100%"
                placeholder="可选，选择后自动带出客户"
                @change="onOrderChange"
              >
                <el-option
                  v-for="o in orders"
                  :key="o.id"
                  :label="`${o.order_no} ${o.customer_name || ''}`"
                  :value="o.id"
                />
              </el-select>
            </el-form-item>
          </el-col>
        </el-row>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>退货明细</b>
        <el-button size="small" :icon="Plus" @click="addLine">添加明细</el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="款式" min-width="150">
          <template #default="{ row }">
            <el-select v-model="row.style_id" filterable style="width: 100%" placeholder="款式">
              <el-option
                v-for="s in styles"
                :key="s.id"
                :label="`${s.style_no || ''} ${s.name || ''}`"
                :value="s.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="颜色" min-width="120">
          <template #default="{ row }">
            <el-select v-model="row.color_id" filterable style="width: 100%" placeholder="颜色">
              <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="尺码" min-width="110">
          <template #default="{ row }">
            <el-select v-model="row.size_id" filterable style="width: 100%" placeholder="尺码">
              <el-option v-for="z in sizes" :key="z.id" :label="z.name" :value="z.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="100">
          <template #default="{ row }"><el-input v-model="row.qty" placeholder="数量" /></template>
        </el-table-column>
        <el-table-column label="单价" width="110">
          <template #default="{ row }"><el-input v-model="row.unit_price" placeholder="单价" /></template>
        </el-table-column>
        <el-table-column label="处置方式" width="130">
          <template #default="{ row }">
            <el-select v-model="row.disposition" style="width: 100%">
              <el-option label="重新入库" value="RESTOCK" />
              <el-option label="报废" value="SCRAP" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请添加退货明细" /></template>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>

    <el-drawer v-model="drawer" title="退货单详情" size="680px">
      <el-descriptions :column="2" border v-if="current">
        <el-descriptions-item label="退货单号">{{ current.return_no }}</el-descriptions-item>
        <el-descriptions-item label="类型">{{ kindLabel(current.kind) }}</el-descriptions-item>
        <el-descriptions-item label="客户">{{ current.customer_name }}</el-descriptions-item>
        <el-descriptions-item label="仓库">{{ current.warehouse_name }}</el-descriptions-item>
        <el-descriptions-item label="关联销售单">{{ current.order_no || '-' }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag :type="statusType(current.status)" size="small">{{ statusLabel(current.status) }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="创建时间">{{ fmt(current.created_at) }}</el-descriptions-item>
        <el-descriptions-item label="过账时间">{{ fmt(current.posted_at) }}</el-descriptions-item>
        <el-descriptions-item label="备注" :span="2">{{ current.remark || '-' }}</el-descriptions-item>
      </el-descriptions>
      <h3 class="section-title">退货明细</h3>
      <el-table :data="current?.lines || []" border stripe>
        <el-table-column prop="style_no" label="款号" min-width="110" />
        <el-table-column prop="style_name" label="款式" min-width="120" />
        <el-table-column prop="color_name" label="颜色" width="100" />
        <el-table-column prop="size_name" label="尺码" width="90" />
        <el-table-column prop="qty" label="数量" width="90" />
        <el-table-column label="单价" width="100">
          <template #default="{ row }">￥{{ row.unit_price }}</template>
        </el-table-column>
        <el-table-column label="处置" width="100">
          <template #default="{ row }">{{ dispositionLabel(row.disposition) }}</template>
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
import { masterApi, returnsApi, salesApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const kind = ref('')
const status = ref('')
const loading = ref(false)

const customers = ref<any[]>([])
const warehouses = ref<any[]>([])
const styles = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])
const orders = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  customer_id: null,
  warehouse_id: null,
  kind: 'RETURN',
  sales_order_id: null,
  remark: '',
  idempotency_key: '',
  lines: [] as any[],
})

const drawer = ref(false)
const current = ref<any>(null)

function newIdempotencyKey() {
  return (crypto as any).randomUUID?.() || String(Date.now())
}
function fmt(v: any) {
  if (!v) return '-'
  return new Date(v).toLocaleString('zh-CN', { hour12: false })
}
function kindLabel(k: string) {
  return k === 'RETURN' ? '退货' : k === 'EXCHANGE' ? '换货' : k || '-'
}
function dispositionLabel(d: string) {
  return d === 'RESTOCK' ? '重新入库' : d === 'SCRAP' ? '报废' : d || '-'
}
function statusLabel(s: string) {
  return s === 'DRAFT' ? '草稿' : s === 'POSTED' ? '已过账' : s === 'CANCELLED' ? '已取消' : s
}
function statusType(s: string) {
  return s === 'POSTED' ? 'success' : s === 'CANCELLED' ? 'danger' : 'info'
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await returnsApi.list({
      page: page.value,
      page_size: pageSize.value,
      keyword: keyword.value || undefined,
      kind: kind.value || undefined,
      status: status.value || undefined,
    })
    rows.value = r.items
    total.value = r.total
  } finally {
    loading.value = false
  }
}

function addLine() {
  form.lines.push({ style_id: null, color_id: null, size_id: null, qty: '', unit_price: '', disposition: 'RESTOCK' })
}

function onOrderChange(id: string) {
  if (!id) return
  const o = orders.value.find((x) => x.id === id)
  if (o && o.customer_id) form.customer_id = o.customer_id
}

async function openCreate() {
  form.customer_id = null
  form.warehouse_id = null
  form.kind = 'RETURN'
  form.sales_order_id = null
  form.remark = ''
  form.idempotency_key = newIdempotencyKey()
  form.lines = []
  addLine()
  try {
    const r = await salesApi.orders({ page: 1, page_size: 200 })
    orders.value = r.items || []
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.customer_id) {
    ElMessage.warning('请选择客户')
    return
  }
  if (!form.warehouse_id) {
    ElMessage.warning('请选择退货仓库')
    return
  }
  const lines = (form.lines || []).filter((l: any) => l.style_id)
  if (!lines.length) {
    ElMessage.warning('请至少录入一条退货明细')
    return
  }
  for (const l of lines) {
    if (!l.color_id || !l.size_id) {
      ElMessage.warning('请为每条明细选择颜色和尺码')
      return
    }
    if (Number(l.qty) <= 0) {
      ElMessage.warning('退货数量必须大于 0')
      return
    }
  }
  saving.value = true
  try {
    await returnsApi.create({
      sales_order_id: form.sales_order_id || null,
      customer_id: form.customer_id,
      warehouse_id: form.warehouse_id,
      kind: form.kind,
      remark: form.remark || undefined,
      idempotency_key: form.idempotency_key,
      lines: lines.map((l: any) => ({
        style_id: l.style_id,
        color_id: l.color_id,
        size_id: l.size_id,
        qty: l.qty,
        unit_price: l.unit_price,
        disposition: l.disposition,
      })),
    })
    ElMessage.success('已创建退货单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

async function detail(row: any) {
  current.value = await returnsApi.get(row.id)
  drawer.value = true
}

async function post(row: any) {
  try {
    await ElMessageBox.confirm(`过账退货单 ${row.return_no}？过账后将按处置方式处理库存并红冲应收。`, '提示', {
      type: 'warning',
    })
  } catch {
    return
  }
  await returnsApi.post(row.id)
  ElMessage.success('已过账')
  await reload()
}

async function cancel(row: any) {
  try {
    await ElMessageBox.confirm(`取消退货单 ${row.return_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await returnsApi.cancel(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    ;[customers.value, warehouses.value, styles.value, colors.value, sizes.value] = await Promise.all([
      masterApi.all('customers'),
      masterApi.all('warehouses'),
      masterApi.all('styles'),
      masterApi.all('colors'),
      masterApi.all('sizes'),
    ])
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
