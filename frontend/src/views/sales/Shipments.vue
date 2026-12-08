<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索发货单号/销售单号"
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
      <el-button v-if="auth.has('manage_sales')" type="primary" :icon="Plus" @click="openCreate">
        新增发货
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="shipment_no" label="发货单号" min-width="150" />
      <el-table-column label="关联配货单" min-width="150">
        <template #default="{ row }">{{ row.allocation_no }}</template>
      </el-table-column>
      <el-table-column label="关联销售单" min-width="150">
        <template #default="{ row }">{{ row.order_no }}</template>
      </el-table-column>
      <el-table-column prop="customer_name" label="客户" min-width="130" />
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
            type="primary"
            @click="post(row)"
          >过账</el-button>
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

    <el-dialog v-model="dialog" title="新增发货单" width="1000px" top="5vh">
      <el-form :model="form" label-width="100px">
        <el-form-item label="配货单" required>
          <el-select
            v-model="form.allocation_id"
            filterable
            style="width: 100%"
            placeholder="选择已确认的配货单"
            @change="onAllocationChange"
          >
            <el-option
              v-for="a in allocations"
              :key="a.id"
              :label="`${a.allocation_no} ${a.order_no} ${a.customer_name || ''}`"
              :value="a.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>发货明细</b>
        <span class="muted">默认按配货规格发货；改动规格即视为替代规格，须填写替代原因</span>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="配货数量" width="90">
          <template #default="{ row }">{{ row._allocated_qty }}</template>
        </el-table-column>
        <el-table-column label="实际款式" min-width="150">
          <template #default="{ row }">
            <el-select v-model="row.actual_style_id" filterable style="width: 100%" placeholder="款式">
              <el-option
                v-for="s in styles"
                :key="s.id"
                :label="`${s.style_no || ''} ${s.name || ''}`"
                :value="s.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="实际颜色" min-width="120">
          <template #default="{ row }">
            <el-select v-model="row.actual_color_id" filterable style="width: 100%" placeholder="颜色">
              <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="实际尺码" min-width="110">
          <template #default="{ row }">
            <el-select v-model="row.actual_size_id" filterable style="width: 100%" placeholder="尺码">
              <el-option v-for="z in sizes" :key="z.id" :label="z.name" :value="z.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="发货数量" width="120">
          <template #default="{ row }">
            <el-input v-model="row.actual_qty" placeholder="数量" />
          </template>
        </el-table-column>
        <el-table-column label="替代原因" min-width="160">
          <template #default="{ row }">
            <el-input
              v-model="row.substitution_reason"
              placeholder="替代规格时必填"
              :disabled="!isSub(row)"
            />
          </template>
        </el-table-column>
        <template #empty><el-empty description="请先选择配货单" /></template>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>

    <el-drawer v-model="drawer" title="发货单详情" size="680px">
      <el-descriptions :column="2" border v-if="current">
        <el-descriptions-item label="发货单号">{{ current.shipment_no }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag :type="statusType(current.status)" size="small">{{ statusLabel(current.status) }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="关联配货单">{{ current.allocation_no }}</el-descriptions-item>
        <el-descriptions-item label="关联销售单">{{ current.order_no }}</el-descriptions-item>
        <el-descriptions-item label="客户">{{ current.customer_name }}</el-descriptions-item>
        <el-descriptions-item label="备注">{{ current.remark || '-' }}</el-descriptions-item>
        <el-descriptions-item label="创建时间">{{ fmt(current.created_at) }}</el-descriptions-item>
        <el-descriptions-item label="过账时间">{{ fmt(current.posted_at) }}</el-descriptions-item>
      </el-descriptions>
      <h3 class="section-title">发货明细</h3>
      <el-table :data="current?.lines || []" border stripe>
        <el-table-column prop="style_no" label="款号" min-width="110" />
        <el-table-column prop="style_name" label="款式" min-width="120" />
        <el-table-column prop="color_name" label="颜色" width="100" />
        <el-table-column prop="size_name" label="尺码" width="90" />
        <el-table-column prop="actual_qty" label="发货数量" width="100" />
        <el-table-column label="替代" width="80">
          <template #default="{ row }">
            <el-tag v-if="row.is_substitution" type="warning" size="small">是</el-tag>
            <span v-else>-</span>
          </template>
        </el-table-column>
        <el-table-column prop="substitution_reason" label="替代原因" min-width="140" show-overflow-tooltip />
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

const allocations = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])
const styles = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  allocation_id: null,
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
function statusLabel(s: string) {
  return s === 'DRAFT' ? '草稿' : s === 'POSTED' ? '已过账' : s === 'CANCELLED' ? '已取消' : s
}
function statusType(s: string) {
  return s === 'POSTED' ? 'success' : s === 'CANCELLED' ? 'danger' : 'info'
}
function colorIdByName(name: string) {
  const c = colors.value.find((x) => x.name === name)
  return c ? c.id : null
}
function sizeIdByName(name: string) {
  const z = sizes.value.find((x) => x.name === name)
  return z ? z.id : null
}
function isSub(row: any) {
  return (
    !!row._orig &&
    (row.actual_style_id !== row._orig.style_id ||
      row.actual_color_id !== row._orig.color_id ||
      row.actual_size_id !== row._orig.size_id)
  )
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await salesApi.shipments({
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

async function onAllocationChange(id: string) {
  form.lines = []
  if (!id) return
  try {
    const d = await salesApi.getAllocation(id)
    form.lines = (d.lines || []).map((l: any) => {
      const color_id = colorIdByName(l.color_name)
      const size_id = sizeIdByName(l.size_name)
      return {
        allocation_line_id: l.allocation_line_id || l.id,
        _orig: { style_id: l.style_id, color_id, size_id },
        _allocated_qty: l.allocated_qty,
        actual_style_id: l.style_id,
        actual_color_id: color_id,
        actual_size_id: size_id,
        actual_qty: l.allocated_qty,
        substitution_reason: '',
      }
    })
  } catch {
    /* ignore */
  }
}

async function openCreate() {
  form.allocation_id = null
  form.remark = ''
  form.idempotency_key = newIdempotencyKey()
  form.lines = []
  try {
    const r = await salesApi.allocations({ page: 1, page_size: 200, status: 'CONFIRMED' })
    allocations.value = r.items || []
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.allocation_id) {
    ElMessage.warning('请选择配货单')
    return
  }
  const lines = form.lines || []
  if (!lines.length) {
    ElMessage.warning('该配货单没有明细')
    return
  }
  for (const l of lines) {
    if (!l.actual_style_id || !l.actual_color_id || !l.actual_size_id) {
      ElMessage.warning('请为每条明细选择实际款式/颜色/尺码')
      return
    }
    if (Number(l.actual_qty) <= 0) {
      ElMessage.warning('发货数量必须大于 0')
      return
    }
    if (isSub(l) && !(l.substitution_reason || '').trim()) {
      ElMessage.warning('替代规格发货须填写替代原因')
      return
    }
  }
  const payload = {
    allocation_id: form.allocation_id,
    idempotency_key: form.idempotency_key,
    remark: form.remark || undefined,
    lines: lines.map((l: any) => ({
      allocation_line_id: l.allocation_line_id,
      actual_style_id: l.actual_style_id,
      actual_color_id: l.actual_color_id,
      actual_size_id: l.actual_size_id,
      actual_qty: l.actual_qty,
      is_substitution: isSub(l),
      substitution_reason: isSub(l) ? l.substitution_reason : undefined,
      customer_confirmed: false,
    })),
  }
  saving.value = true
  try {
    await salesApi.createShipment(payload)
    ElMessage.success('已创建发货单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

async function detail(row: any) {
  current.value = await salesApi.getShipment(row.id)
  drawer.value = true
}

async function post(row: any) {
  try {
    await ElMessageBox.confirm(`过账发货单 ${row.shipment_no}？过账后将扣减成品库存并生成应收。`, '提示', {
      type: 'warning',
    })
  } catch {
    return
  }
  await salesApi.postShipment(row.id)
  ElMessage.success('已过账')
  await reload()
}

async function cancel(row: any) {
  try {
    await ElMessageBox.confirm(`取消发货单 ${row.shipment_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await salesApi.cancelShipment(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    ;[styles.value, colors.value, sizes.value] = await Promise.all([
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
