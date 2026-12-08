<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索工序编号/名称"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button
        v-if="auth.has('manage_piece_rate')"
        type="primary"
        :icon="Plus"
        @click="openCreate"
      >
        新增单价
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column label="工序" min-width="180">
        <template #default="{ row }">{{ row.process_code }} {{ row.process_name }}</template>
      </el-table-column>
      <el-table-column label="适用员工" min-width="150">
        <template #default="{ row }">
          <el-tag v-if="!row.employee_id" type="info" size="small">通用</el-tag>
          <span v-else>{{ row.employee_name }}</span>
        </template>
      </el-table-column>
      <el-table-column label="单价" min-width="120">
        <template #default="{ row }">
          <span class="money">￥{{ row.rate_amount }}</span>
        </template>
      </el-table-column>
      <el-table-column label="生效时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.effective_from) }}</template>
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

    <el-dialog v-model="dialog" title="新增计件单价" width="520px">
      <el-form :model="form" label-width="120px">
        <el-form-item label="工序" required>
          <el-select
            v-model="form.process_id"
            filterable
            style="width: 100%"
            placeholder="选择工序"
          >
            <el-option
              v-for="p in processes"
              :key="p.id"
              :label="`${p.code} ${p.name}`"
              :value="p.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="适用员工">
          <el-select
            v-model="form.employee_id"
            filterable
            clearable
            style="width: 100%"
            placeholder="留空表示通用"
          >
            <el-option
              v-for="e in employees"
              :key="e.id"
              :label="`${e.employee_no} ${e.name}`"
              :value="e.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="单价" required>
          <el-input v-model="form.rate_amount" placeholder="如 2.50" />
        </el-form-item>
        <el-form-item label="生效时间">
          <el-date-picker
            v-model="form.effective_from"
            type="datetime"
            style="width: 100%"
            placeholder="留空取当前时间"
            value-format="YYYY-MM-DDTHH:mm:ssZ"
          />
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
import { Plus, Search, Refresh } from '@element-plus/icons-vue'
import { masterApi, wageApi } from '@/api'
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
const processes = ref<any[]>([])
const employees = ref<any[]>([])
const form = reactive<any>({
  process_id: null,
  employee_id: null,
  rate_amount: '',
  effective_from: '',
})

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
    const r = await wageApi.rates({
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

async function openCreate() {
  form.process_id = null
  form.employee_id = null
  form.rate_amount = ''
  form.effective_from = ''
  try {
    if (!processes.value.length) processes.value = await masterApi.all('processes')
    if (!employees.value.length) employees.value = await masterApi.all('employees')
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.process_id) {
    ElMessage.warning('请选择工序')
    return
  }
  if (form.rate_amount === '' || form.rate_amount === null) {
    ElMessage.warning('请输入单价')
    return
  }
  saving.value = true
  try {
    const body: any = { process_id: form.process_id, rate_amount: form.rate_amount }
    if (form.employee_id) body.employee_id = form.employee_id
    if (form.effective_from) body.effective_from = form.effective_from
    await wageApi.createRate(body)
    ElMessage.success('已新增')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

onMounted(reload)
</script>
