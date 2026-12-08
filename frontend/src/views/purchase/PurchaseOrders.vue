<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索采购单号/供应商"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 160px" @change="reload">
        <el-option v-for="s in STATUSES" :key="s.value" :label="s.label" :value="s.value" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_purchase')" type="primary" :icon="Plus" @click="openCreate">
        新增采购单
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="采购单号" min-width="150" />
      <el-table-column prop="supplier_name" label="供应商" min-width="150" />
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="行数 / 金额" min-width="160">
        <template #default="{ row }">
          <span v-if="row.line_count !== null">{{ row.line_count }} 行 / ￥{{ row.total_amount }}</span>
          <span v-else class="muted">-</span>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="250" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="goDetail(row)">详情</el-button>
          <el-button
            v-if="auth.has('manage_purchase') && row.status === 'DRAFT'"
            size="small"
            type="success"
            @click="doConfirm(row)"
          >确认</el-button>
          <el-button
            v-if="auth.has('manage_purchase') && row.status === 'CONFIRMED'"
            size="small"
            type="warning"
            @click="doClose(row)"
          >关闭</el-button>
          <el-button
            v-if="auth.has('manage_purchase') && (row.status === 'DRAFT' || row.status === 'CONFIRMED')"
            size="small"
            type="danger"
            @click="doCancel(row)"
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

    <el-dialog v-model="dialog" title="新增采购单" width="820px" top="6vh">
      <el-form :model="form" label-width="90px">
        <el-form-item label="供应商" required>
          <el-select v-model="form.supplier_id" filterable placeholder="选择供应商" style="width: 100%">
            <el-option v-for="s in suppliers" :key="s.id" :label="`${s.code} ${s.name}`" :value="s.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>采购明细</b>
        <el-button size="small" :icon="Plus" @click="addLine">添加明细</el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="物料" min-width="230">
          <template #default="{ row }">
            <el-select v-model="row.material_id" filterable placeholder="选择物料" style="width: 100%">
              <el-option v-for="m in materials" :key="m.id" :label="`${m.code} ${m.name}`" :value="m.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="订购数量" width="150">
          <template #default="{ row }">
            <el-input v-model="row.order_qty" placeholder="数量" />
          </template>
        </el-table-column>
        <el-table-column label="单价" width="140">
          <template #default="{ row }">
            <el-input v-model="row.unit_price" placeholder="如 2.50" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请添加采购明细" /></template>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search, Refresh } from '@element-plus/icons-vue'
import { masterApi, purchaseApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()

const STATUSES = [
  { label: '草稿', value: 'DRAFT' },
  { label: '已确认', value: 'CONFIRMED' },
  { label: '已关闭', value: 'CLOSED' },
  { label: '已取消', value: 'CANCELLED' },
]

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const status = ref('')
const loading = ref(false)

const suppliers = ref<any[]>([])
const materials = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  supplier_id: null,
  remark: '',
  lines: [] as any[],
})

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

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await purchaseApi.orders({
      page: page.value,
      page_size: pageSize.value,
      keyword: keyword.value || undefined,
      status: status.value || undefined,
    })
    rows.value = (r.items || []).map((x: any) => ({ ...x, line_count: null, total_amount: '' }))
    total.value = r.total
    void loadMeta()
  } finally {
    loading.value = false
  }
}

async function loadMeta() {
  await Promise.all(
    rows.value.map(async (row) => {
      try {
        const d = await purchaseApi.getOrder(row.id)
        const lines = d.lines || []
        row.line_count = lines.length
        let sum = 0
        for (const l of lines) sum += Number(l.order_qty || 0) * Number(l.unit_price || 0)
        row.total_amount = sum.toFixed(2)
      } catch {
        /* ignore */
      }
    }),
  )
}

function addLine() {
  form.lines.push({ material_id: null, order_qty: '', unit_price: '' })
}

async function openCreate() {
  form.supplier_id = null
  form.remark = ''
  form.lines = [{ material_id: null, order_qty: '', unit_price: '' }]
  try {
    if (!suppliers.value.length) suppliers.value = await masterApi.all('suppliers')
    if (!materials.value.length) materials.value = await masterApi.all('materials')
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.supplier_id) {
    ElMessage.warning('请选择供应商')
    return
  }
  const lines = (form.lines || [])
    .filter((l: any) => l.material_id)
    .map((l: any) => ({ material_id: l.material_id, order_qty: l.order_qty, unit_price: l.unit_price || '0' }))
  if (!lines.length) {
    ElMessage.warning('请至少录入一条采购明细')
    return
  }
  for (const l of lines) {
    if (Number(l.order_qty) <= 0) {
      ElMessage.warning('采购数量必须大于 0')
      return
    }
  }
  saving.value = true
  try {
    await purchaseApi.createOrder({
      supplier_id: form.supplier_id,
      remark: form.remark || undefined,
      lines,
    })
    ElMessage.success('已创建采购单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

function goDetail(row: any) {
  router.push({ name: 'purchase-order-detail', params: { id: row.id } })
}

async function doConfirm(row: any) {
  try {
    await ElMessageBox.confirm(`确认采购单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await purchaseApi.confirmOrder(row.id)
  ElMessage.success('已确认')
  await reload()
}

async function doClose(row: any) {
  try {
    await ElMessageBox.confirm(`关闭采购单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await purchaseApi.closeOrder(row.id)
  ElMessage.success('已关闭')
  await reload()
}

async function doCancel(row: any) {
  try {
    await ElMessageBox.confirm(`取消采购单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await purchaseApi.cancelOrder(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(reload)
</script>

<style scoped>
.line-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin: 8px 0 10px;
}
</style>
