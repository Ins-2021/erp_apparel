<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索单号/款号/款式名"
        clearable
        style="width: 240px"
        @change="onFilter"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 160px" @change="onFilter">
        <el-option v-for="s in STATUSES" :key="s.value" :label="s.label" :value="s.value" />
      </el-select>
      <el-button @click="onFilter">查询</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_production')" type="primary" :icon="Plus" @click="openCreate">
        新增生产单
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="单号" min-width="140" />
      <el-table-column label="款号 / 款式" min-width="180">
        <template #default="{ row }">
          <div>{{ row.style_no }}</div>
          <div class="muted">{{ row.style_name }}</div>
        </template>
      </el-table-column>
      <el-table-column label="客户" min-width="140">
        <template #default="{ row }">{{ row.customer_name || '-' }}</template>
      </el-table-column>
      <el-table-column prop="plan_qty" label="计划数量" width="100" />
      <el-table-column label="计划交期" width="120">
        <template #default="{ row }">{{ row.plan_end_date || '-' }}</template>
      </el-table-column>
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="270" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="goDetail(row)">查看</el-button>
          <el-button
            v-if="auth.has('manage_production') && row.status === 'DRAFT'"
            size="small"
            type="success"
            @click="doConfirm(row)"
          >确认</el-button>
          <el-button
            v-if="auth.has('manage_production') && row.status === 'CONFIRMED'"
            size="small"
            type="warning"
            @click="doClose(row)"
          >关闭</el-button>
          <el-button
            v-if="auth.has('manage_production') && (row.status === 'DRAFT' || row.status === 'CONFIRMED')"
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

    <el-dialog v-model="dialog" title="新增生产单" width="760px" top="6vh">
      <el-form :model="form" label-width="100px">
        <el-form-item label="款式" required>
          <el-select v-model="form.style_id" filterable placeholder="选择款式" style="width: 100%">
            <el-option
              v-for="s in styles"
              :key="s.id"
              :label="`${s.style_no} ${s.name}`"
              :value="s.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="客户">
          <el-select v-model="form.customer_id" filterable clearable placeholder="可留空" style="width: 100%">
            <el-option v-for="c in customers" :key="c.id" :label="`${c.code} ${c.name}`" :value="c.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="计划开始">
          <el-date-picker
            v-model="form.plan_start_date"
            type="date"
            value-format="YYYY-MM-DD"
            placeholder="选择日期"
            style="width: 100%"
          />
        </el-form-item>
        <el-form-item label="计划结束">
          <el-date-picker
            v-model="form.plan_end_date"
            type="date"
            value-format="YYYY-MM-DD"
            placeholder="选择日期"
            style="width: 100%"
          />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" type="textarea" :rows="2" />
        </el-form-item>
        <el-form-item label="规格矩阵" required>
          <div style="width: 100%">
            <el-table :data="form.specs" size="small" border>
              <el-table-column label="颜色" min-width="150">
                <template #default="{ row }">
                  <el-select v-model="row.color_id" filterable placeholder="颜色" style="width: 100%">
                    <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
                  </el-select>
                </template>
              </el-table-column>
              <el-table-column label="尺码" min-width="150">
                <template #default="{ row }">
                  <el-select v-model="row.size_id" filterable placeholder="尺码" style="width: 100%">
                    <el-option v-for="s in sizes" :key="s.id" :label="s.name" :value="s.id" />
                  </el-select>
                </template>
              </el-table-column>
              <el-table-column label="计划数量" width="150">
                <template #default="{ row }">
                  <el-input-number v-model="row.plan_qty" :min="0" :controls="false" style="width: 100%" />
                </template>
              </el-table-column>
              <el-table-column label="操作" width="80">
                <template #default="{ $index }">
                  <el-button size="small" type="danger" text @click="form.specs.splice($index, 1)">
                    删除
                  </el-button>
                </template>
              </el-table-column>
            </el-table>
            <el-button style="margin-top: 8px" size="small" :icon="Plus" @click="addSpec">添加规格</el-button>
          </div>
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
import { useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search } from '@element-plus/icons-vue'
import { masterApi, productionApi } from '@/api'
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

const dialog = ref(false)
const saving = ref(false)
const styles = ref<any[]>([])
const customers = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])

const form = reactive<any>({
  style_id: null,
  customer_id: null,
  plan_start_date: null,
  plan_end_date: null,
  remark: '',
  specs: [],
})

function statusText(s: string): any {
  return ({ DRAFT: '草稿', CONFIRMED: '已确认', CLOSED: '已关闭', CANCELLED: '已取消' } as any)[s] || s
}
function statusType(s: string): any {
  return ({ DRAFT: 'info', CONFIRMED: 'warning', CLOSED: 'success', CANCELLED: 'danger' } as any)[s] || 'info'
}

async function reload() {
  loading.value = true
  try {
    const r = await productionApi.list({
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

function onFilter() {
  page.value = 1
  reload()
}
function onPage(p: number) {
  page.value = p
  reload()
}

function emptySpec() {
  return { color_id: null, size_id: null, plan_qty: 1 }
}
function addSpec() {
  form.specs.push(emptySpec())
}

function openCreate() {
  form.style_id = null
  form.customer_id = null
  form.plan_start_date = null
  form.plan_end_date = null
  form.remark = ''
  form.specs = [emptySpec()]
  dialog.value = true
}

async function save() {
  if (!form.style_id) {
    ElMessage.warning('请选择款式')
    return
  }
  const specs = form.specs
    .filter((s: any) => s.color_id && s.size_id && s.plan_qty != null)
    .map((s: any) => ({ color_id: s.color_id, size_id: s.size_id, plan_qty: s.plan_qty }))
  if (specs.length === 0) {
    ElMessage.warning('请至少录入一行规格')
    return
  }
  saving.value = true
  try {
    const body: any = { style_id: form.style_id, group_ids: [], employee_ids: [], specs }
    if (form.customer_id) body.customer_id = form.customer_id
    if (form.plan_start_date) body.plan_start_date = form.plan_start_date
    if (form.plan_end_date) body.plan_end_date = form.plan_end_date
    if (form.remark) body.remark = form.remark
    await productionApi.create(body)
    ElMessage.success('已创建')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

function goDetail(row: any) {
  router.push({ name: 'production-order-detail', params: { id: row.id } })
}

async function doConfirm(row: any) {
  try {
    await ElMessageBox.confirm(`确认生产单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await productionApi.confirm(row.id)
  ElMessage.success('已确认')
  await reload()
}

async function doClose(row: any) {
  try {
    await ElMessageBox.confirm(`关闭生产单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await productionApi.close(row.id)
  ElMessage.success('已关闭')
  await reload()
}

async function doCancel(row: any) {
  try {
    await ElMessageBox.confirm(`取消生产单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await productionApi.cancel(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    ;[styles.value, customers.value, colors.value, sizes.value] = await Promise.all([
      masterApi.all('styles'),
      masterApi.all('customers'),
      masterApi.all('colors'),
      masterApi.all('sizes'),
    ])
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
