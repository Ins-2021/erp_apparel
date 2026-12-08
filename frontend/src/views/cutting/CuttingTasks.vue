<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索任务号/生产单号"
        clearable
        style="width: 240px"
        @change="onFilter"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-button @click="onFilter">查询</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_cutting')" type="primary" :icon="Plus" @click="openCreate">
        新增裁床登记
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="task_no" label="任务号" min-width="140" />
      <el-table-column prop="order_no" label="生产单号" min-width="140" />
      <el-table-column prop="color_name" label="颜色" width="110" />
      <el-table-column prop="size_name" label="尺码" width="100" />
      <el-table-column prop="cut_qty" label="裁剪数量" width="100" />
      <el-table-column label="裁床工" width="110">
        <template #default="{ row }">{{ row.cutter || '-' }}</template>
      </el-table-column>
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.cut_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="100" fixed="right">
        <template #default="{ row }">
          <el-button
            v-if="auth.has('manage_cutting') && row.status === 'POSTED'"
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

    <el-dialog v-model="dialog" title="新增裁床登记" width="560px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="生产单" required>
          <el-select
            v-model="form.production_order_id"
            filterable
            placeholder="选择已确认的生产单"
            style="width: 100%"
          >
            <el-option
              v-for="o in orders"
              :key="o.id"
              :label="`${o.order_no} ${o.style_no || ''} ${o.style_name || ''}`"
              :value="o.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="颜色" required>
          <el-select v-model="form.color_id" filterable placeholder="选择颜色" style="width: 100%">
            <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="尺码" required>
          <el-select v-model="form.size_id" filterable placeholder="选择尺码" style="width: 100%">
            <el-option v-for="s in sizes" :key="s.id" :label="s.name" :value="s.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="裁剪数量" required>
          <el-input-number v-model="form.cut_qty" :min="1" :controls="false" style="width: 100%" />
        </el-form-item>
        <el-form-item label="裁床工">
          <el-input v-model="form.cutter" placeholder="裁床工姓名（可选）" />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" type="textarea" :rows="2" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search } from '@element-plus/icons-vue'
import { cuttingApi, masterApi, productionApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const loading = ref(false)

const dialog = ref(false)
const saving = ref(false)
const orders = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])

const form = reactive<any>({
  production_order_id: null,
  color_id: null,
  size_id: null,
  cut_qty: 1,
  cutter: '',
  remark: '',
})

function statusText(s: string): any {
  return ({ POSTED: '已登记', CANCELLED: '已取消' } as any)[s] || s
}
function statusType(s: string): any {
  return ({ POSTED: 'success', CANCELLED: 'danger' } as any)[s] || 'info'
}
function fmt(t: string) {
  if (!t) return '-'
  return new Date(t).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false })
}

async function reload() {
  loading.value = true
  try {
    const r = await cuttingApi.list({
      page: page.value,
      page_size: pageSize.value,
      keyword: keyword.value || undefined,
    })
    rows.value = r.items
    total.value = r.total
  } finally {
    loading.value = false
  }
}

function onFilter() {
  page.value = 1
  reload()
}
function onPage(p: number) {
  page.value = p
  reload()
}

async function openCreate() {
  form.production_order_id = null
  form.color_id = null
  form.size_id = null
  form.cut_qty = 1
  form.cutter = ''
  form.remark = ''
  dialog.value = true
}

async function save() {
  if (!form.production_order_id || !form.color_id || !form.size_id) {
    ElMessage.warning('请选择生产单、颜色与尺码')
    return
  }
  if (!form.cut_qty || form.cut_qty <= 0) {
    ElMessage.warning('裁剪数量必须大于 0')
    return
  }
  saving.value = true
  try {
    const body: any = {
      production_order_id: form.production_order_id,
      color_id: form.color_id,
      size_id: form.size_id,
      cut_qty: form.cut_qty,
    }
    if (form.cutter) body.cutter = form.cutter
    if (form.remark) body.remark = form.remark
    await cuttingApi.create(body)
    ElMessage.success('已登记')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

async function doCancel(row: any) {
  try {
    await ElMessageBox.confirm(`确认取消裁床任务 ${row.task_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await cuttingApi.cancel(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    const [o, c, s] = await Promise.all([
      productionApi.list({ page: 1, page_size: 500, status: 'CONFIRMED' }),
      masterApi.all('colors'),
      masterApi.all('sizes'),
    ])
    orders.value = o.items
    colors.value = c
    sizes.value = s
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
