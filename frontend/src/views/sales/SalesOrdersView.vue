<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">销售订单</h2>
      <el-button v-if="auth.can('sales_write')" type="primary" @click="openCreate"><el-icon><Plus /></el-icon>&nbsp;新增销售订单</el-button>
    </div>

    <div class="toolbar">
      <el-select v-model="query.status" placeholder="状态" clearable style="width: 140px" @change="load(1)">
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已确认" value="CONFIRMED" />
        <el-option label="已关闭" value="CLOSED" />
      </el-select>
      <el-input v-model="query.keyword" placeholder="按订单号 / 客户搜索" clearable style="width: 240px" @keyup.enter="load(1)" />
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="订单号" width="180" />
      <el-table-column prop="customer_code_snapshot" label="客户编号" width="130" />
      <el-table-column prop="customer_name_snapshot" label="客户名称" min-width="160" />
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="remark" label="备注" min-width="140" show-overflow-tooltip />
      <el-table-column prop="created_at" label="创建时间" width="180" class-name="num" />
      <el-table-column label="操作" width="220" fixed="right">
        <template #default="{ row }">
          <el-button link type="primary" @click="openDetail(row)">详情</el-button>
          <el-button v-if="row.status === 'DRAFT'" link type="success" @click="confirm(row)">确认</el-button>
          <el-button v-if="row.status === 'CONFIRMED'" link type="warning" @click="close(row)">关闭</el-button>
        </template>
      </el-table-column>
      <template #empty><span class="muted">暂无数据</span></template>
    </el-table>

    <div class="pager">
      <el-pagination
        layout="total, prev, pager, next"
        :total="total"
        :page-size="query.page_size"
        :current-page="query.page"
        @current-change="load"
      />
    </div>

    <!-- 新增销售订单 -->
    <el-dialog v-model="dialog" title="新增销售订单" width="940px" top="6vh">
      <el-form label-width="90px">
        <el-form-item label="客户" required>
          <el-select v-model="form.customer_id" filterable placeholder="请选择客户" style="width: 320px">
            <el-option v-for="c in customers" :key="c.id" :label="`${c.code} ${c.name}`" :value="c.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="款号" required>
          <el-select v-model="form.style_id" filterable placeholder="选择款号后生成 颜色×尺码 矩阵" style="width: 320px" @change="rebuildMatrix">
            <el-option v-for="s in styles" :key="s.id" :label="`${s.code} ${s.name || ''}`" :value="s.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="form.remark" type="textarea" style="width: 460px" /></el-form-item>
      </el-form>

      <div v-if="form.style_id" class="muted" style="margin: 4px 0 8px">
        填写各颜色 × 尺码的需求数量（仅数量大于 0 的单元格生成明细行），单价按颜色行填写。
      </div>
      <el-table v-if="form.style_id" :data="matrixRows" border max-height="360">
        <el-table-column prop="color_name" label="颜色" width="140" fixed />
        <el-table-column v-for="sz in sizes" :key="sz.id" :label="sz.name" width="120" align="center">
          <template #default="{ row }">
            <el-input-number
              v-model="row.cells[sz.id].qty"
              :min="0"
              size="small"
              controls-position="right"
              style="width: 108px"
            />
          </template>
        </el-table-column>
        <el-table-column label="单价" width="150">
          <template #default="{ row }">
            <el-input v-model="row.price" size="small" placeholder="0.00" />
          </template>
        </el-table-column>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">保存</el-button>
      </template>
    </el-dialog>

    <!-- 订单详情 -->
    <el-dialog v-model="detailDialog" title="销售订单详情" width="900px" top="8vh">
      <template v-if="detail">
        <el-descriptions :column="2" border size="small">
          <el-descriptions-item label="订单号">{{ detail.order_no }}</el-descriptions-item>
          <el-descriptions-item label="状态">
            <el-tag :type="statusType(detail.status)" size="small">{{ statusText(detail.status) }}</el-tag>
          </el-descriptions-item>
          <el-descriptions-item label="客户">{{ detail.customer_code_snapshot }} {{ detail.customer_name_snapshot }}</el-descriptions-item>
          <el-descriptions-item label="创建时间">{{ detail.created_at }}</el-descriptions-item>
          <el-descriptions-item label="备注" :span="2">{{ detail.remark || '-' }}</el-descriptions-item>
        </el-descriptions>
        <el-table :data="detail.lines" border stripe size="small" style="margin-top: 12px">
          <el-table-column prop="style_no_snapshot" label="款号" width="120" />
          <el-table-column prop="color_name_snapshot" label="颜色" width="110" />
          <el-table-column prop="size_name_snapshot" label="尺码" width="90" />
          <el-table-column prop="demand_qty" label="需求数量" width="100" align="right" class-name="num" />
          <el-table-column prop="unit_price" label="单价" width="100" align="right" class-name="num" />
          <el-table-column prop="allocated_qty" label="已配量" width="90" align="right" class-name="num" />
          <el-table-column prop="shipped_qty" label="已发量" width="90" align="right" class-name="num" />
          <el-table-column label="剩余待履约" width="110" align="right" class-name="num">
            <template #default="{ row }"><span class="num">{{ row.demand_qty - row.shipped_qty }}</span></template>
          </el-table-column>
          <template #empty><span class="muted">暂无明细</span></template>
        </el-table>
      </template>
      <template #footer><el-button @click="detailDialog = false">关闭</el-button></template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { masterApi, salesApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, status: undefined as string | undefined, keyword: '' })

const customers = ref<any[]>([])
const styles = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({ customer_id: undefined, style_id: undefined, remark: '' })
const matrixRows = ref<any[]>([])

const detailDialog = ref(false)
const detail = ref<any>(null)

function statusText(s: string) {
  return { DRAFT: '草稿', CONFIRMED: '已确认', CLOSED: '已关闭' }[s] || s
}
function statusType(s: string) {
  return ({ DRAFT: 'info', CONFIRMED: 'success', CLOSED: 'warning' } as any)[s] || 'info'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await salesApi.orders(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadMasters() {
  if (customers.value.length) return
  const [c, st, co, sz] = await Promise.all([
    masterApi.all('customers'),
    masterApi.all('styles'),
    masterApi.all('colors'),
    masterApi.all('sizes'),
  ])
  customers.value = c
  styles.value = st
  colors.value = co
  sizes.value = sz
}

async function openCreate() {
  await loadMasters()
  Object.assign(form, { customer_id: undefined, style_id: undefined, remark: '' })
  matrixRows.value = []
  dialog.value = true
}

function rebuildMatrix() {
  matrixRows.value = colors.value.map((c) => {
    const cells: Record<string, any> = {}
    for (const sz of sizes.value) cells[sz.id] = { qty: 0 }
    return { color_id: c.id, color_name: c.name, price: '', cells }
  })
}

function buildLines(): any[] {
  const lines: any[] = []
  for (const row of matrixRows.value) {
    for (const sz of sizes.value) {
      const qty = row.cells[sz.id]?.qty || 0
      if (qty > 0) {
        lines.push({
          style_id: form.style_id,
          color_id: row.color_id,
          size_id: sz.id,
          demand_qty: qty,
          unit_price: (row.price || '0').toString(),
        })
      }
    }
  }
  return lines
}

async function save() {
  if (!form.customer_id) {
    ElMessage.warning('请选择客户')
    return
  }
  if (!form.style_id) {
    ElMessage.warning('请选择款号')
    return
  }
  const lines = buildLines()
  if (!lines.length) {
    ElMessage.warning('请至少填写一个颜色的需求数量')
    return
  }
  saving.value = true
  try {
    await salesApi.createOrder({ customer_id: form.customer_id, remark: form.remark, lines })
    ElMessage.success('已创建')
    dialog.value = false
    await load(1)
  } finally {
    saving.value = false
  }
}

async function confirm(row: any) {
  await ElMessageBox.confirm(`确定确认订单「${row.order_no}」？`, '提示', { type: 'warning' })
  await salesApi.confirmOrder(row.id, row.version)
  ElMessage.success('已确认')
  await load()
}

async function close(row: any) {
  await ElMessageBox.confirm(`确定关闭订单「${row.order_no}」？`, '提示', { type: 'warning' })
  await salesApi.closeOrder(row.id, row.version)
  ElMessage.success('已关闭')
  await load()
}

async function openDetail(row: any) {
  detail.value = await salesApi.order(row.id)
  detailDialog.value = true
}

load(1)
</script>
