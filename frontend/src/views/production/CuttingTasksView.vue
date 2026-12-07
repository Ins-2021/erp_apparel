<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">裁床登记</h2>
      <el-button v-if="canWrite" type="primary" @click="openCreate">
        <el-icon><Plus /></el-icon>&nbsp;新增裁床任务
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="task_no" label="裁床单号" width="150" />
      <el-table-column prop="style_no_snapshot" label="款号" width="130" />
      <el-table-column prop="plan_cut_qty" label="计划裁片数" width="120" class-name="num" />
      <el-table-column label="实际裁片数" width="120" class-name="num">
        <template #default="{ row }">{{ row.actual_cut_qty ?? '—' }}</template>
      </el-table-column>
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="row.status === 'COMPLETED' ? 'success' : 'info'" size="small">
            {{ row.status === 'COMPLETED' ? '已完成' : '待完成' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="remark" label="备注" min-width="140">
        <template #default="{ row }">{{ row.remark || '—' }}</template>
      </el-table-column>
      <el-table-column label="创建时间" width="170">
        <template #default="{ row }">{{ fmtDateTime(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="160" fixed="right">
        <template #default="{ row }">
          <el-button v-if="canWrite && row.status === 'PENDING'" link type="primary" @click="openComplete(row)">
            完成
          </el-button>
          <el-button v-if="canWrite && row.status === 'COMPLETED'" link type="warning" @click="openCorrect(row)">
            更正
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

    <!-- 新增裁床任务 -->
    <el-dialog v-model="createDialog" title="新增裁床任务" width="480px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="生产单" required>
          <el-select v-model="form.production_order_id" filterable placeholder="选择进行中的生产单" style="width: 100%">
            <el-option
              v-for="o in orders"
              :key="o.id"
              :label="`${o.order_no} (${o.style_no_snapshot})`"
              :value="o.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="计划裁片数" required>
          <el-input-number v-model="form.plan_cut_qty" :min="1" />
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="form.remark" type="textarea" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="createDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">创建</el-button>
      </template>
    </el-dialog>

    <!-- 完成 -->
    <el-dialog v-model="completeDialog" title="完成裁床任务" width="420px">
      <el-form label-width="100px">
        <el-form-item label="实际裁片数" required>
          <el-input-number v-model="completeForm.actual_cut_qty" :min="0" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="completeDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doComplete">完成</el-button>
      </template>
    </el-dialog>

    <!-- 更正 -->
    <el-dialog v-model="correctDialog" title="更正裁床任务" width="420px">
      <el-form label-width="100px">
        <el-form-item label="更正数量" required>
          <el-input-number v-model="correctForm.delta_qty" :min="-99999" :max="99999" />
        </el-form-item>
        <el-form-item label="更正原因" required>
          <el-input v-model="correctForm.reason" type="textarea" placeholder="必填" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="correctDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doCorrect">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { productionApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('cutting_write'))

const rows = ref<any[]>([])
const orders = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20 })

const createDialog = ref(false)
const completeDialog = ref(false)
const correctDialog = ref(false)
const saving = ref(false)
const current = ref<any>(null)
const form = reactive<any>({ production_order_id: undefined, plan_cut_qty: 1, remark: '' })
const completeForm = reactive<any>({ actual_cut_qty: 0, version: 0 })
const correctForm = reactive<any>({ delta_qty: 0, reason: '' })

function fmtDateTime(v?: string) {
  return v ? v.replace('T', ' ').slice(0, 19) : '—'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await productionApi.cuttingList(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadOrders() {
  try {
    const res = await productionApi.list({ page: 1, page_size: 200 })
    orders.value = (res.items || []).filter((o: any) => o.status === 'DRAFT' || o.status === 'CONFIRMED')
  } catch {
    orders.value = []
  }
}

function openCreate() {
  Object.assign(form, { production_order_id: undefined, plan_cut_qty: 1, remark: '' })
  createDialog.value = true
}

async function save() {
  if (!form.production_order_id) {
    ElMessage.warning('请选择生产单')
    return
  }
  if (!form.plan_cut_qty || form.plan_cut_qty <= 0) {
    ElMessage.warning('计划裁片数必须为正整数')
    return
  }
  saving.value = true
  try {
    await productionApi.cuttingCreate({
      production_order_id: form.production_order_id,
      plan_cut_qty: form.plan_cut_qty,
      remark: form.remark,
    })
    ElMessage.success('已创建裁床任务')
    createDialog.value = false
    await load(1)
  } finally {
    saving.value = false
  }
}

function openComplete(row: any) {
  current.value = row
  Object.assign(completeForm, { actual_cut_qty: row.actual_cut_qty ?? row.plan_cut_qty ?? 0, version: row.version })
  completeDialog.value = true
}

async function doComplete() {
  if (completeForm.actual_cut_qty == null || completeForm.actual_cut_qty < 0) {
    ElMessage.warning('实际裁片数不能为负')
    return
  }
  saving.value = true
  try {
    await productionApi.cuttingComplete(current.value.id, {
      actual_cut_qty: completeForm.actual_cut_qty,
      version: completeForm.version,
    })
    ElMessage.success('已完成')
    completeDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

function openCorrect(row: any) {
  current.value = row
  Object.assign(correctForm, { delta_qty: 0, reason: '' })
  correctDialog.value = true
}

async function doCorrect() {
  if (!correctForm.reason?.trim()) {
    ElMessage.warning('更正必须填写原因')
    return
  }
  if (!correctForm.delta_qty) {
    ElMessage.warning('更正数量不能为 0')
    return
  }
  saving.value = true
  try {
    await productionApi.cuttingCorrect(current.value.id, {
      reason: correctForm.reason.trim(),
      delta_qty: correctForm.delta_qty,
    })
    ElMessage.success('已更正')
    correctDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

load(1)
loadOrders()
</script>
