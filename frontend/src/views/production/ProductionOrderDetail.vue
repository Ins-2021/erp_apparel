<template>
  <div class="page" v-loading="loading">
    <div class="page-header">
      <h2 class="page-title">
        生产单 {{ order.order_no || '' }}
        <el-tag v-if="order.status" :type="STATUS_TAG[order.status] || 'info'" size="small" style="margin-left: 8px">
          {{ STATUS_LABELS[order.status] || order.status }}
        </el-tag>
      </h2>
      <div>
        <el-button v-if="canWrite && order.status === 'DRAFT'" type="success" @click="confirmOrder">确认</el-button>
        <el-button
          v-if="canWrite && (order.status === 'DRAFT' || order.status === 'CONFIRMED')"
          type="danger"
          @click="closeOrder"
        >
          关闭
        </el-button>
        <el-button @click="router.back()">返回</el-button>
      </div>
    </div>

    <el-descriptions :column="3" border style="margin-bottom: 16px">
      <el-descriptions-item label="款号">{{ order.style_no_snapshot || '—' }}</el-descriptions-item>
      <el-descriptions-item label="款名">{{ order.style_name_snapshot || '—' }}</el-descriptions-item>
      <el-descriptions-item label="来源">{{ SOURCE_LABELS[order.source] || order.source || '—' }}</el-descriptions-item>
      <el-descriptions-item label="流程">{{ FLOW_LABELS[order.flow] || order.flow || '—' }}</el-descriptions-item>
      <el-descriptions-item label="计划交期">{{ order.plan_due_date || '—' }}</el-descriptions-item>
      <el-descriptions-item label="备注">{{ order.remark || '—' }}</el-descriptions-item>
    </el-descriptions>

    <!-- 规格矩阵 -->
    <div class="page-header">
      <h3 class="page-title" style="font-size: 15px">颜色 / 尺码规格</h3>
      <el-button v-if="canWrite && editable" size="small" type="primary" @click="openAddSpec">
        <el-icon><Plus /></el-icon>&nbsp;添加规格
      </el-button>
    </div>
    <el-table :data="order.specs || []" border stripe size="small">
      <el-table-column label="颜色" min-width="120">
        <template #default="{ row }">{{ row.color_code_snapshot }} {{ row.color_name_snapshot }}</template>
      </el-table-column>
      <el-table-column label="尺码" min-width="100">
        <template #default="{ row }">{{ row.size_code_snapshot }} {{ row.size_name_snapshot }}</template>
      </el-table-column>
      <el-table-column prop="plan_qty" label="计划数量" width="110" class-name="num" />
      <el-table-column v-if="canWrite && editable" label="操作" width="90">
        <template #default="{ row }">
          <el-button link type="primary" @click="openEditSpec(row)">编辑</el-button>
        </template>
      </el-table-column>
      <template #empty><span class="muted">暂无规格</span></template>
    </el-table>

    <!-- 分配：组别 / 员工 -->
    <div class="page-header" style="margin-top: 20px">
      <h3 class="page-title" style="font-size: 15px">生产分配</h3>
      <el-button v-if="canWrite" size="small" type="primary" :loading="savingAssign" @click="saveAssignments">
        保存分配
      </el-button>
    </div>
    <el-form label-width="90px" style="max-width: 640px">
      <el-form-item label="组别">
        <el-select v-model="assignForm.group_ids" multiple filterable placeholder="选择组别" style="width: 100%">
          <el-option v-for="g in groups" :key="g.id" :label="`${g.code} ${g.name}`" :value="g.id" />
        </el-select>
      </el-form-item>
      <el-form-item label="员工">
        <el-select v-model="assignForm.employee_ids" multiple filterable placeholder="选择员工" style="width: 100%">
          <el-option v-for="e in employees" :key="e.id" :label="`${e.employee_no} ${e.name}`" :value="e.id" />
        </el-select>
      </el-form-item>
    </el-form>

    <!-- 报工码 -->
    <div class="page-header" style="margin-top: 20px">
      <h3 class="page-title" style="font-size: 15px">报工码</h3>
    </div>
    <div class="toolbar">
      <el-select v-model="reportSpecId" placeholder="选择规格" style="width: 260px">
        <el-option
          v-for="s in order.specs || []"
          :key="s.id"
          :label="`${s.color_name_snapshot} / ${s.size_name_snapshot}`"
          :value="s.id"
        />
      </el-select>
      <el-button type="primary" :disabled="!reportSpecId" @click="genCode">生成报工码</el-button>
      <template v-if="reportCode">
        <el-tag size="large" type="success" style="margin-left: 8px">{{ reportCode }}</el-tag>
        <el-button @click="copyCode">复制</el-button>
      </template>
    </div>

    <!-- 规格编辑弹窗 -->
    <el-dialog v-model="specDialog" :title="specEditing ? '编辑规格' : '添加规格'" width="460px">
      <el-form :model="specForm" label-width="90px">
        <el-form-item label="颜色" required>
          <el-select v-model="specForm.color_id" filterable placeholder="选择颜色" style="width: 100%" @change="syncSpec">
            <el-option v-for="c in colors" :key="c.id" :label="`${c.code} ${c.name}`" :value="c.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="尺码" required>
          <el-select v-model="specForm.size_id" filterable placeholder="选择尺码" style="width: 100%" @change="syncSpec">
            <el-option v-for="s in sizes" :key="s.id" :label="`${s.code} ${s.name}`" :value="s.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="计划数量" required>
          <el-input-number v-model="specForm.plan_qty" :min="0" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="specDialog = false">取消</el-button>
        <el-button type="primary" :loading="savingSpec" @click="saveSpec">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { employeeApi, masterApi, productionApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const route = useRoute()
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
const SOURCE_LABELS: Record<string, string> = { ORDER: '接单生产', STOCK: '自主备货', REORDER: '返单补货' }
const FLOW_LABELS: Record<string, string> = { QUICK: '快捷流程', STANDARD: '标准流程' }

const id = route.params.id as string

const loading = ref(false)
const order = reactive<any>({ specs: [] })
const colors = ref<any[]>([])
const sizes = ref<any[]>([])
const groups = ref<any[]>([])
const employees = ref<any[]>([])

const editable = computed(() => order.status === 'DRAFT' || order.status === 'CONFIRMED')

const assignForm = reactive<{ group_ids: string[]; employee_ids: string[] }>({ group_ids: [], employee_ids: [] })
const savingAssign = ref(false)

const specDialog = ref(false)
const specEditing = ref(false)
const savingSpec = ref(false)
const specForm = reactive<any>({ color_id: undefined, size_id: undefined, plan_qty: 0, version: undefined })

const reportSpecId = ref('')
const reportCode = ref('')

function applyDetail(d: any) {
  Object.assign(order, d)
  specForm.version = undefined
  assignForm.group_ids = (d.group_ids || []).slice()
  assignForm.employee_ids = (d.employee_ids || []).slice()
}

async function load() {
  loading.value = true
  try {
    const d = await productionApi.get(id)
    applyDetail(d)
  } finally {
    loading.value = false
  }
}

async function loadRefs() {
  colors.value = await masterApi.all('colors')
  sizes.value = await masterApi.all('sizes')
  groups.value = await masterApi.all('groups')
  const res = await employeeApi.list({ page: 1, page_size: 200 })
  employees.value = res.items
}

async function confirmOrder() {
  await ElMessageBox.confirm('确定确认该生产单？', '提示', { type: 'warning' })
  const d = await productionApi.confirm(id, order.version)
  applyDetail(d)
  ElMessage.success('已确认')
}

async function closeOrder() {
  await ElMessageBox.confirm('确定关闭该生产单？关闭后不可再调整。', '提示', { type: 'warning' })
  const d = await productionApi.close(id, order.version)
  applyDetail(d)
  ElMessage.success('已关闭')
}

function openAddSpec() {
  specEditing.value = false
  Object.assign(specForm, { color_id: undefined, size_id: undefined, plan_qty: 0, version: undefined })
  specDialog.value = true
}
function openEditSpec(row: any) {
  specEditing.value = true
  Object.assign(specForm, {
    color_id: row.color_id,
    size_id: row.size_id,
    plan_qty: row.plan_qty,
    version: row.version,
  })
  specDialog.value = true
}
function syncSpec() {
  const existing = (order.specs || []).find(
    (s: any) => s.color_id === specForm.color_id && s.size_id === specForm.size_id,
  )
  if (existing) {
    specForm.plan_qty = existing.plan_qty
    specForm.version = existing.version
  } else {
    specForm.version = undefined
  }
}
async function saveSpec() {
  if (!specForm.color_id || !specForm.size_id) {
    ElMessage.warning('请选择颜色与尺码')
    return
  }
  savingSpec.value = true
  try {
    const body: any = { color_id: specForm.color_id, size_id: specForm.size_id, plan_qty: specForm.plan_qty }
    if (specForm.version != null) body.version = specForm.version
    const d = await productionApi.upsertSpec(id, body)
    applyDetail(d)
    specDialog.value = false
    ElMessage.success('已保存规格')
  } finally {
    savingSpec.value = false
  }
}

async function saveAssignments() {
  savingAssign.value = true
  try {
    const d = await productionApi.setAssignments(id, {
      group_ids: assignForm.group_ids,
      employee_ids: assignForm.employee_ids,
    })
    applyDetail(d)
    ElMessage.success('已保存分配')
  } finally {
    savingAssign.value = false
  }
}

async function genCode() {
  const res = await productionApi.createReportCode(id, reportSpecId.value)
  reportCode.value = res.code
  ElMessage.success('已生成报工码')
}
function copyCode() {
  navigator.clipboard?.writeText(reportCode.value)
  ElMessage.success('已复制')
}

load()
loadRefs()
</script>
