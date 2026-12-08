<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索返工任务号/订单号"
        clearable
        style="width: 240px"
        @change="onFilter"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 160px" @change="onFilter">
        <el-option label="待完成" value="PENDING" />
        <el-option label="已完成" value="DONE" />
      </el-select>
      <el-button @click="onFilter">查询</el-button>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="task_no" label="返工任务号" min-width="140" />
      <el-table-column label="来源报工" min-width="150">
        <template #default="{ row }">{{ row.source_report_id || '-' }}</template>
      </el-table-column>
      <el-table-column prop="order_no" label="订单号" min-width="130" />
      <el-table-column prop="process_name" label="工序" min-width="110" />
      <el-table-column prop="qty" label="数量" width="80" />
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="100" fixed="right">
        <template #default="{ row }">
          <el-button
            v-if="auth.has('review_report') && row.status === 'PENDING'"
            size="small"
            type="primary"
            @click="openComplete(row)"
          >完成</el-button>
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

    <el-dialog v-model="dialog" title="完成返工" width="480px">
      <el-descriptions :column="2" border size="small" style="margin-bottom: 12px">
        <el-descriptions-item label="返工任务号">{{ current.task_no }}</el-descriptions-item>
        <el-descriptions-item label="返工数量">{{ current.qty }}</el-descriptions-item>
      </el-descriptions>
      <el-form :model="form" label-width="110px">
        <el-form-item label="合格数量">
          <el-input-number v-model="form.ok_qty" :min="0" :controls="false" style="width: 100%" />
        </el-form-item>
        <el-form-item label="次品数量">
          <el-input-number v-model="form.scrap_qty" :min="0" :controls="false" style="width: 100%" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="submit">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Refresh, Search } from '@element-plus/icons-vue'
import { reportingApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const status = ref('')
const loading = ref(false)
const saving = ref(false)

const dialog = ref(false)
const current = ref<any>({})
const form = reactive<any>({ ok_qty: 0, scrap_qty: 0, version: 0 })

function statusText(s: string): any {
  return ({ PENDING: '待完成', DONE: '已完成' } as any)[s] || s
}
function statusType(s: string): any {
  return ({ PENDING: 'warning', DONE: 'success' } as any)[s] || 'info'
}

async function reload() {
  loading.value = true
  try {
    const r = await reportingApi.reworkList({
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

function openComplete(row: any) {
  current.value = row
  form.ok_qty = row.qty
  form.scrap_qty = 0
  form.version = row.version
  dialog.value = true
}

async function submit() {
  if (form.ok_qty + form.scrap_qty !== current.value.qty) {
    ElMessage.warning(`合格 + 报废 必须等于返工数量 ${current.value.qty}`)
    return
  }
  saving.value = true
  try {
    await reportingApi.completeRework(current.value.id, {
      ok_qty: form.ok_qty,
      scrap_qty: form.scrap_qty,
      version: form.version,
    })
    ElMessage.success('返工任务已完成')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

onMounted(reload)
</script>
