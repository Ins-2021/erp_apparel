<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索费用单号/类别"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_finance')" type="primary" :icon="Plus" @click="openCreate">
        新增费用
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="expense_no" label="费用单号" min-width="140" />
      <el-table-column prop="category" label="类别" min-width="140" />
      <el-table-column label="金额" min-width="120" align="right">
        <template #default="{ row }"><span class="money">￥{{ row.amount }}</span></template>
      </el-table-column>
      <el-table-column label="发生时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.occurred_at) }}</template>
      </el-table-column>
      <el-table-column prop="remark" label="备注" min-width="160" show-overflow-tooltip />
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

    <el-dialog v-model="dialog" title="新增费用" width="520px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="类别" required>
          <el-input v-model="form.category" placeholder="如 办公费 / 运费" />
        </el-form-item>
        <el-form-item label="金额" required>
          <el-input v-model="form.amount" placeholder="金额，如 1200.00" />
        </el-form-item>
        <el-form-item label="发生时间">
          <el-date-picker
            v-model="form.occurred_at"
            type="datetime"
            placeholder="默认当前时间"
            style="width: 100%"
          />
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
import { financeApi } from '@/api'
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
const form = reactive<any>({ category: '', amount: '', occurred_at: null, remark: '' })

function fmt(t: string) {
  if (!t) return '-'
  return new Date(t).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false })
}

async function reload() {
  loading.value = true
  try {
    const r = await financeApi.expenses({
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

function onPage(p: number) {
  page.value = p
  reload()
}

function openCreate() {
  form.category = ''
  form.amount = ''
  form.occurred_at = null
  form.remark = ''
  dialog.value = true
}

async function save() {
  if (!form.category.trim()) return ElMessage.warning('请填写费用类别')
  if (!form.amount) return ElMessage.warning('请填写金额')
  saving.value = true
  try {
    const body: any = {
      category: form.category.trim(),
      amount: String(form.amount),
      remark: form.remark || undefined,
    }
    if (form.occurred_at) body.occurred_at = new Date(form.occurred_at).toISOString()
    await financeApi.createExpense(body)
    ElMessage.success('已新增费用')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

onMounted(reload)
</script>
