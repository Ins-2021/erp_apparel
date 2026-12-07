<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">返工任务</h2>
    </div>

    <div class="toolbar">
      <el-select v-model="query.status" placeholder="状态" clearable style="width: 140px" @change="load(1)">
        <el-option label="待处理" value="PENDING" />
        <el-option label="已完成" value="DONE" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="task_no" label="返工单号" width="150" />
      <el-table-column prop="qty" label="返工数量" width="110" class-name="num" />
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="row.status === 'DONE' ? 'success' : 'warning'" size="small">
            {{ row.status === 'DONE' ? '已完成' : '待处理' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="合格/报废" width="120" class-name="num">
        <template #default="{ row }">
          <span v-if="row.ok_qty != null">{{ row.ok_qty }}/{{ row.scrap_qty }}</span>
          <span v-else class="muted">—</span>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" width="170">
        <template #default="{ row }">{{ fmtDateTime(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="160" fixed="right">
        <template #default="{ row }">
          <el-button v-if="canWrite && row.status === 'PENDING'" link type="primary" @click="openComplete(row)">
            完成
          </el-button>
          <el-button v-if="canWrite" link type="warning" @click="openRemake(row)">补做</el-button>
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

    <!-- 完成 -->
    <el-dialog v-model="completeDialog" title="完成返工任务" width="440px">
      <el-form label-width="100px">
        <el-form-item label="返工数量">
          <span class="num">{{ current?.qty }}</span>
        </el-form-item>
        <el-form-item label="合格数量" required>
          <el-input-number v-model="completeForm.ok_qty" :min="0" />
        </el-form-item>
        <el-form-item label="报废数量" required>
          <el-input-number v-model="completeForm.scrap_qty" :min="0" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="completeDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doComplete">提交</el-button>
      </template>
    </el-dialog>

    <!-- 补做 -->
    <el-dialog v-model="remakeDialog" title="建立补做需求" width="420px">
      <el-form label-width="100px">
        <el-form-item label="补做数量" required>
          <el-input-number v-model="remakeForm.qty" :min="1" />
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="remakeForm.remark" /></el-form-item>
      </el-form>
      <div class="muted" style="font-size: 12px">补做数量不能超过该任务的报废数量。</div>
      <template #footer>
        <el-button @click="remakeDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="doRemake">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { reportApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('rework_write'))

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, status: undefined as string | undefined })

const completeDialog = ref(false)
const remakeDialog = ref(false)
const saving = ref(false)
const current = ref<any>(null)
const completeForm = reactive<any>({ ok_qty: 0, scrap_qty: 0, version: 0 })
const remakeForm = reactive<any>({ qty: 1, remark: '' })

function fmtDateTime(v?: string) {
  return v ? v.replace('T', ' ').slice(0, 19) : '—'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await reportApi.reworkList(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

function openComplete(row: any) {
  current.value = row
  Object.assign(completeForm, { ok_qty: row.qty, scrap_qty: 0, version: row.version })
  completeDialog.value = true
}

async function doComplete() {
  const sum = (completeForm.ok_qty || 0) + (completeForm.scrap_qty || 0)
  if (sum !== current.value.qty) {
    ElMessage.warning('合格数与报废数之和必须等于返工数量')
    return
  }
  saving.value = true
  try {
    await reportApi.reworkComplete(current.value.id, {
      ok_qty: completeForm.ok_qty,
      scrap_qty: completeForm.scrap_qty,
      version: completeForm.version,
    })
    ElMessage.success('已完成')
    completeDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

function openRemake(row: any) {
  current.value = row
  Object.assign(remakeForm, { qty: 1, remark: '' })
  remakeDialog.value = true
}

async function doRemake() {
  if (!remakeForm.qty || remakeForm.qty <= 0) {
    ElMessage.warning('补做数量必须为正整数')
    return
  }
  saving.value = true
  try {
    await reportApi.reworkRemake(current.value.id, { qty: remakeForm.qty, remark: remakeForm.remark })
    ElMessage.success('已建立补做需求')
    remakeDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

load(1)
</script>
