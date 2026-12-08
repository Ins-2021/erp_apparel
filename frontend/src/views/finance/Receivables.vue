<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索单号/客户/来源类型"
        clearable
        style="width: 260px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 160px" @change="reload">
        <el-option v-for="s in STATUS_OPTIONS" :key="s.value" :label="s.label" :value="s.value" />
      </el-select>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_finance')" type="primary" :icon="Plus" @click="openCreate">
        新增应收
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="doc_no" label="单号" min-width="130" />
      <el-table-column prop="customer_name" label="客户" min-width="140" />
      <el-table-column prop="source_type" label="来源类型" min-width="110" />
      <el-table-column label="金额" min-width="120" align="right">
        <template #default="{ row }"><span class="money">￥{{ row.amount }}</span></template>
      </el-table-column>
      <el-table-column label="已核销/已收" min-width="130" align="right">
        <template #default="{ row }"><span class="money">￥{{ row.settled_amount }}</span></template>
      </el-table-column>
      <el-table-column label="状态" width="120">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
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

    <el-dialog v-model="dialog" title="新增应收" width="520px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="客户" required>
          <el-select v-model="form.customer_id" filterable placeholder="请选择客户" style="width: 100%">
            <el-option v-for="c in customers" :key="c.id" :label="`${c.code} ${c.name}`" :value="c.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="来源类型" required>
          <el-input v-model="form.source_type" placeholder="如 SALES / MANUAL" />
        </el-form-item>
        <el-form-item label="金额" required>
          <el-input v-model="form.amount" placeholder="金额，如 1200.00" />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" type="textarea" :rows="2" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus, Search } from '@element-plus/icons-vue'
import { financeApi, masterApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const STATUS_OPTIONS = [
  { value: 'OPEN', label: '未结' },
  { value: 'PARTIAL', label: '部分核销' },
  { value: 'SETTLED', label: '已结清' },
]

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const status = ref('')
const loading = ref(false)

const customers = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({ customer_id: null, source_type: '', amount: '', remark: '' })

function statusText(s: string) {
  return STATUS_OPTIONS.find((x) => x.value === s)?.label || s
}
function statusType(s: string) {
  return ({ OPEN: 'warning', PARTIAL: 'primary', SETTLED: 'success' } as any)[s] || 'info'
}
function fmt(t: string) {
  if (!t) return '-'
  return new Date(t).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false })
}

async function reload() {
  loading.value = true
  try {
    const r = await financeApi.receivables({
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

function onPage(p: number) {
  page.value = p
  reload()
}

function openCreate() {
  form.customer_id = null
  form.source_type = ''
  form.amount = ''
  form.remark = ''
  dialog.value = true
}

async function save() {
  if (!form.customer_id) return ElMessage.warning('请选择客户')
  if (!form.source_type.trim()) return ElMessage.warning('请填写来源类型')
  if (!form.amount) return ElMessage.warning('请填写金额')
  saving.value = true
  try {
    await financeApi.createReceivable({
      customer_id: form.customer_id,
      source_type: form.source_type.trim(),
      amount: String(form.amount),
      remark: form.remark || undefined,
    })
    ElMessage.success('已新增应收')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

onMounted(async () => {
  try {
    customers.value = await masterApi.all('customers')
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
