<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">生产单</h2>
      <el-button v-if="canWrite" type="primary" @click="openCreate">
        <el-icon><Plus /></el-icon>&nbsp;新增生产单
      </el-button>
    </div>

    <div class="toolbar">
      <el-input
        v-model="query.keyword"
        placeholder="按生产单号 / 款号搜索"
        clearable
        style="width: 240px"
        @keyup.enter="load(1)"
      />
      <el-select v-model="query.status" placeholder="状态" clearable style="width: 140px" @change="load(1)">
        <el-option v-for="(label, val) in STATUS_LABELS" :key="val" :label="label" :value="val" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="生产单号" width="150" />
      <el-table-column prop="style_no_snapshot" label="款号" width="130" />
      <el-table-column prop="style_name_snapshot" label="款名" min-width="140" />
      <el-table-column label="来源" width="110">
        <template #default="{ row }">{{ SOURCE_LABELS[row.source] || row.source }}</template>
      </el-table-column>
      <el-table-column label="流程" width="110">
        <template #default="{ row }">{{ FLOW_LABELS[row.flow] || row.flow }}</template>
      </el-table-column>
      <el-table-column label="计划交期" width="120">
        <template #default="{ row }">{{ row.plan_due_date || '—' }}</template>
      </el-table-column>
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="STATUS_TAG[row.status] || 'info'" size="small">
            {{ STATUS_LABELS[row.status] || row.status }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" width="170">
        <template #default="{ row }">{{ fmtDateTime(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="200" fixed="right">
        <template #default="{ row }">
          <el-button link type="primary" @click="goDetail(row)">详情</el-button>
          <el-button v-if="row.status === 'DRAFT'" link type="success" @click="confirm(row)">确认</el-button>
          <el-button
            v-if="row.status === 'DRAFT' || row.status === 'CONFIRMED'"
            link
            type="danger"
            @click="close(row)"
          >
            关闭
          </el-button>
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

    <el-dialog v-model="dialog" title="新增生产单" width="520px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="来源" required>
          <el-select v-model="form.source" style="width: 100%">
            <el-option v-for="(label, val) in SOURCE_LABELS" :key="val" :label="label" :value="val" />
          </el-select>
        </el-form-item>
        <el-form-item label="流程" required>
          <el-select v-model="form.flow" style="width: 100%">
            <el-option v-for="(label, val) in FLOW_LABELS" :key="val" :label="label" :value="val" />
          </el-select>
        </el-form-item>
        <el-form-item label="款号" required>
          <el-select v-model="form.style_id" filterable placeholder="选择款号" style="width: 100%">
            <el-option v-for="s in styles" :key="s.id" :label="`${s.code} ${s.name}`" :value="s.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="计划交期" :required="form.flow === 'STANDARD'">
          <el-date-picker
            v-model="form.plan_due_date"
            type="date"
            value-format="YYYY-MM-DD"
            placeholder="标准流程必填"
            style="width: 100%"
          />
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="form.remark" type="textarea" /></el-form-item>
      </el-form>
      <div class="muted" style="font-size: 12px">
        提示：创建后可进入详情页添加颜色/尺码规格、分配组别与员工。
      </div>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">创建</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { masterApi, productionApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const router = useRouter()
const canWrite = computed(() => auth.can('production_write'))

const STATUS_LABELS: Record<string, string> = {
  DRAFT: '草稿',
  CONFIRMED: '已确认',
  CLOSED: '已关闭',
  CANCELLED: '已取消',
}
const STATUS_TAG: Record<string, string> = {
  DRAFT: 'info',
  CONFIRMED: 'warning',
  CLOSED: 'success',
  CANCELLED: 'danger',
}
const SOURCE_LABELS: Record<string, string> = {
  ORDER: '接单生产',
  STOCK: '自主备货',
  REORDER: '返单补货',
}
const FLOW_LABELS: Record<string, string> = {
  QUICK: '快捷流程',
  STANDARD: '标准流程',
}

const rows = ref<any[]>([])
const styles = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({
  page: 1,
  page_size: 20,
  status: undefined as string | undefined,
  keyword: '',
})

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  source: 'ORDER',
  flow: 'QUICK',
  style_id: undefined,
  plan_due_date: undefined,
  remark: '',
})

function fmtDateTime(v?: string) {
  return v ? v.replace('T', ' ').slice(0, 19) : '—'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await productionApi.list(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadRefs() {
  styles.value = await masterApi.all('styles')
}

function openCreate() {
  Object.assign(form, { source: 'ORDER', flow: 'QUICK', style_id: undefined, plan_due_date: undefined, remark: '' })
  dialog.value = true
}

async function save() {
  if (!form.style_id) {
    ElMessage.warning('请选择款号')
    return
  }
  if (form.flow === 'STANDARD' && !form.plan_due_date) {
    ElMessage.warning('标准流程必须填写计划交期')
    return
  }
  saving.value = true
  try {
    const res = await productionApi.create({
      source: form.source,
      flow: form.flow,
      style_id: form.style_id,
      plan_due_date: form.plan_due_date || null,
      remark: form.remark,
    })
    ElMessage.success('已创建生产单')
    dialog.value = false
    router.push(`/production-orders/${res.id}`)
  } finally {
    saving.value = false
  }
}

function goDetail(row: any) {
  router.push(`/production-orders/${row.id}`)
}

async function confirm(row: any) {
  await ElMessageBox.confirm(`确定确认生产单「${row.order_no}」？`, '提示', { type: 'warning' })
  await productionApi.confirm(row.id, row.version)
  ElMessage.success('已确认')
  await load()
}

async function close(row: any) {
  await ElMessageBox.confirm(`确定关闭生产单「${row.order_no}」？关闭后不可再调整。`, '提示', { type: 'warning' })
  await productionApi.close(row.id, row.version)
  ElMessage.success('已关闭')
  await load()
}

load(1)
loadRefs()
</script>
