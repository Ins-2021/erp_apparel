<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索销售单号/客户"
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
      <el-button v-if="auth.has('manage_sales')" type="primary" :icon="Plus" @click="openCreate">
        新增销售单
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="销售单号" min-width="150" />
      <el-table-column prop="customer_name" label="客户" min-width="150" />
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="250" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="goDetail(row)">详情</el-button>
          <el-button
            v-if="auth.has('manage_sales') && row.status === 'DRAFT'"
            size="small"
            type="success"
            @click="doConfirm(row)"
          >确认</el-button>
          <el-button
            v-if="auth.has('manage_sales') && row.status === 'CONFIRMED'"
            size="small"
            type="warning"
            @click="doClose(row)"
          >关闭</el-button>
          <el-button
            v-if="auth.has('manage_sales') && (row.status === 'DRAFT' || row.status === 'CONFIRMED')"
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

    <el-dialog v-model="dialog" title="新增销售单" width="900px" top="6vh">
      <el-form :model="form" label-width="80px">
        <el-form-item label="客户" required>
          <el-select v-model="form.customer_id" filterable placeholder="选择客户" style="width: 100%">
            <el-option v-for="c in customers" :key="c.id" :label="`${c.code} ${c.name}`" :value="c.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>销售明细</b>
        <el-button size="small" :icon="Plus" @click="addLine">添加明细</el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="款式" min-width="180">
          <template #default="{ row }">
            <el-select v-model="row.style_id" filterable placeholder="款式" style="width: 100%">
              <el-option
                v-for="s in styles"
                :key="s.id"
                :label="`${s.style_no} ${s.name}`"
                :value="s.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="颜色" min-width="140">
          <template #default="{ row }">
            <el-select v-model="row.color_id" filterable placeholder="颜色" style="width: 100%">
              <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="尺码" min-width="120">
          <template #default="{ row }">
            <el-select v-model="row.size_id" filterable placeholder="尺码" style="width: 100%">
              <el-option v-for="s in sizes" :key="s.id" :label="s.name" :value="s.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="需求数量" width="120">
          <template #default="{ row }">
            <el-input v-model="row.demand_qty" placeholder="数量" />
          </template>
        </el-table-column>
        <el-table-column label="单价" width="120">
          <template #default="{ row }">
            <el-input v-model="row.unit_price" placeholder="如 2.50" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请添加销售明细" /></template>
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
import { masterApi, salesApi } from '@/api'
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

const customers = ref<any[]>([])
const styles = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  customer_id: null,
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
    const r = await salesApi.orders({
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
  form.lines.push({ style_id: null, color_id: null, size_id: null, demand_qty: '', unit_price: '' })
}

async function openCreate() {
  form.customer_id = null
  form.remark = ''
  form.lines = [{ style_id: null, color_id: null, size_id: null, demand_qty: '', unit_price: '' }]
  try {
    if (!customers.value.length) customers.value = await masterApi.all('customers')
    if (!styles.value.length) styles.value = await masterApi.all('styles')
    if (!colors.value.length) colors.value = await masterApi.all('colors')
    if (!sizes.value.length) sizes.value = await masterApi.all('sizes')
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
  const lines = (form.lines || [])
    .filter((l: any) => l.style_id && l.color_id && l.size_id)
    .map((l: any) => ({
      style_id: l.style_id,
      color_id: l.color_id,
      size_id: l.size_id,
      demand_qty: l.demand_qty,
      unit_price: l.unit_price || '0',
    }))
  if (!lines.length) {
    ElMessage.warning('请至少录入一条销售明细')
    return
  }
  saving.value = true
  try {
    await salesApi.createOrder({
      customer_id: form.customer_id,
      remark: form.remark || undefined,
      lines,
    })
    ElMessage.success('已创建销售单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

function goDetail(row: any) {
  router.push({ name: 'sales-order-detail', params: { id: row.id } })
}

async function doConfirm(row: any) {
  try {
    await ElMessageBox.confirm(`确认销售单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await salesApi.confirmOrder(row.id)
  ElMessage.success('已确认')
  await reload()
}

async function doClose(row: any) {
  try {
    await ElMessageBox.confirm(`关闭销售单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await salesApi.closeOrder(row.id)
  ElMessage.success('已关闭')
  await reload()
}

async function doCancel(row: any) {
  try {
    await ElMessageBox.confirm(`取消销售单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await salesApi.cancelOrder(row.id)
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
