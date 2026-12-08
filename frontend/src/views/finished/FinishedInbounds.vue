<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索入库单号/生产单号"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select
        v-model="status"
        placeholder="全部状态"
        clearable
        style="width: 160px"
        @change="reload"
      >
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已过账" value="POSTED" />
        <el-option label="已作废" value="CANCELLED" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button
        v-if="auth.has('manage_finished')"
        type="primary"
        :icon="Plus"
        @click="openCreate"
      >
        新增入库
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="inbound_no" label="入库单号" min-width="150" />
      <el-table-column label="关联生产单" min-width="160">
        <template #default="{ row }">{{ row.order_no }}</template>
      </el-table-column>
      <el-table-column label="款号/款式" min-width="170">
        <template #default="{ row }">{{ row.style_no }} {{ row.style_name }}</template>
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
            v-if="row.status === 'DRAFT' && auth.has('manage_finished')"
            size="small"
            type="primary"
            @click="post(row)"
          >
            过账
          </el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_finished')"
            size="small"
            type="danger"
            @click="cancel(row)"
          >
            取消
          </el-button>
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

    <el-dialog v-model="dialog" title="新增成品入库" width="820px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="生产单" required>
          <el-select
            v-model="form.production_order_id"
            filterable
            style="width: 100%"
            placeholder="选择已确认/已关闭的生产单"
            @change="onOrderChange"
          >
            <el-option
              v-for="o in orders"
              :key="o.id"
              :label="`${o.order_no} ${o.style_no} ${o.style_name}`"
              :value="o.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="入库仓库" required>
          <el-select v-model="form.warehouse_id" filterable style="width: 100%" placeholder="选择仓库">
            <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>入库明细</b>
        <el-button size="small" :icon="Plus" :disabled="!form.production_order_id" @click="addLine">
          添加明细
        </el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="规格（颜色/尺码）" min-width="240">
          <template #default="{ row }">
            <el-select v-model="row.production_order_spec_id" filterable style="width: 100%" placeholder="选择规格">
              <el-option
                v-for="s in specs"
                :key="s.id"
                :label="`${s.color_name} / ${s.size_name}（计划 ${s.plan_qty}）`"
                :value="s.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="140">
          <template #default="{ row }">
            <el-input v-model="row.qty" placeholder="数量" />
          </template>
        </el-table-column>
        <el-table-column label="超产原因" min-width="160">
          <template #default="{ row }">
            <el-input v-model="row.over_plan_reason" placeholder="超计划时必填" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">
              删除
            </el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请先选择生产单再添加明细" /></template>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>

    <el-drawer v-model="drawer" title="成品入库单详情" size="640px">
      <el-descriptions :column="2" border v-if="current">
        <el-descriptions-item label="入库单号">{{ current.inbound_no }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag :type="statusType(current.status)" size="small">{{ statusLabel(current.status) }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="生产单">{{ current.order_no }}</el-descriptions-item>
        <el-descriptions-item label="款号/款式">{{ current.style_no }} {{ current.style_name }}</el-descriptions-item>
        <el-descriptions-item label="仓库">{{ current.warehouse_name }}</el-descriptions-item>
        <el-descriptions-item label="备注">{{ current.remark || '-' }}</el-descriptions-item>
        <el-descriptions-item label="创建时间">{{ fmt(current.created_at) }}</el-descriptions-item>
        <el-descriptions-item label="过账时间">{{ fmt(current.posted_at) }}</el-descriptions-item>
      </el-descriptions>
      <h3 class="section-title">明细</h3>
      <el-table :data="current?.lines || []" border stripe>
        <el-table-column prop="color_name" label="颜色" min-width="110" />
        <el-table-column prop="size_name" label="尺码" width="100" />
        <el-table-column label="数量" width="100">
          <template #default="{ row }">{{ row.qty }}</template>
        </el-table-column>
        <el-table-column prop="over_plan_reason" label="超产原因" min-width="140">
          <template #default="{ row }">{{ row.over_plan_reason || '-' }}</template>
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
import { finishedApi, masterApi, productionApi } from '@/api'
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
const specs = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  production_order_id: null,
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
  return s === 'DRAFT' ? '草稿' : s === 'POSTED' ? '已过账' : s === 'CANCELLED' ? '已作废' : s
}
function statusType(s: string) {
  return s === 'POSTED' ? 'success' : s === 'CANCELLED' ? 'danger' : 'info'
}

function newIdempotencyKey(): string {
  const c: any = window.crypto || (globalThis as any).crypto
  const key = c && typeof c.randomUUID === 'function' ? c.randomUUID() : ''
  return key || `fi-${Date.now()}-${Math.random().toString(16).slice(2)}`
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await finishedApi.inbounds({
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
  form.lines.push({ production_order_spec_id: null, qty: '', over_plan_reason: '' })
}

async function onOrderChange(id: string) {
  form.lines = []
  specs.value = []
  if (!id) return
  try {
    const o = await productionApi.get(id)
    specs.value = o.specs || []
    if (!form.lines.length && specs.value.length) addLine()
  } catch {
    /* ignore */
  }
}

async function openCreate() {
  form.production_order_id = null
  form.warehouse_id = null
  form.remark = ''
  form.lines = []
  specs.value = []
  try {
    if (!warehouses.value.length) warehouses.value = await masterApi.all('warehouses')
    const r = await productionApi.list({ page: 1, page_size: 500 })
    orders.value = (r.items || []).filter(
      (o: any) => o.status === 'CONFIRMED' || o.status === 'CLOSED',
    )
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.production_order_id) {
    ElMessage.warning('请选择生产单')
    return
  }
  if (!form.warehouse_id) {
    ElMessage.warning('请选择入库仓库')
    return
  }
  const lines = (form.lines || [])
    .filter((l: any) => l.production_order_spec_id)
    .map((l: any) => ({
      production_order_spec_id: l.production_order_spec_id,
      qty: l.qty,
      over_plan_reason: l.over_plan_reason || undefined,
    }))
  if (!lines.length) {
    ElMessage.warning('请至少录入一行入库明细')
    return
  }
  for (const l of lines) {
    if (l.qty === '' || l.qty === null || Number(l.qty) <= 0) {
      ElMessage.warning('入库数量必须大于 0')
      return
    }
  }
  saving.value = true
  try {
    await finishedApi.createInbound({
      production_order_id: form.production_order_id,
      warehouse_id: form.warehouse_id,
      remark: form.remark || undefined,
      idempotency_key: newIdempotencyKey(),
      lines,
    })
    ElMessage.success('已创建入库单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

async function detail(row: any) {
  current.value = await finishedApi.getInbound(row.id)
  drawer.value = true
}

async function post(row: any) {
  try {
    await ElMessageBox.confirm(`确认过账入库单 ${row.inbound_no}？过账后将增加成品库存。`, '提示', {
      type: 'warning',
    })
  } catch {
    return
  }
  await finishedApi.postInbound(row.id)
  ElMessage.success('已过账')
  await reload()
}

async function cancel(row: any) {
  try {
    await ElMessageBox.confirm(`确认作废入库单 ${row.inbound_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await finishedApi.cancelInbound(row.id)
  ElMessage.success('已作废')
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
