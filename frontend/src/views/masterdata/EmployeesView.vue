<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">员工</h2>
      <el-button v-if="canWrite" type="primary" @click="openCreate">
        <el-icon><Plus /></el-icon>&nbsp;新增员工
      </el-button>
    </div>

    <div class="toolbar">
      <el-input v-model="query.keyword" placeholder="按手机号 / 姓名搜索" clearable style="width: 240px" @keyup.enter="load(1)" />
      <el-select v-model="query.is_active" placeholder="状态" clearable style="width: 130px" @change="load(1)">
        <el-option label="启用" :value="true" />
        <el-option label="停用" :value="false" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="employee_no" label="员工编号（手机号）" width="170" />
      <el-table-column prop="name" label="姓名" min-width="120" />
      <el-table-column label="所属组别" min-width="120">
        <template #default="{ row }">{{ groupName(row.group_id) }}</template>
      </el-table-column>
      <el-table-column label="关联账号" min-width="120">
        <template #default="{ row }">{{ accountName(row.account_id) }}</template>
      </el-table-column>
      <el-table-column prop="remark" label="备注" min-width="120" />
      <el-table-column label="状态" width="90">
        <template #default="{ row }">
          <el-tag :type="row.is_active ? 'success' : 'info'" size="small">{{ row.is_active ? '启用' : '停用' }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column v-if="canWrite" label="操作" width="160" fixed="right">
        <template #default="{ row }">
          <el-button link type="primary" @click="openEdit(row)">编辑</el-button>
          <el-button link :type="row.is_active ? 'danger' : 'success'" @click="toggle(row)">
            {{ row.is_active ? '停用' : '启用' }}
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

    <el-dialog v-model="dialog" :title="editId ? '编辑员工' : '新增员工'" width="480px">
      <el-form :model="form" label-width="110px">
        <el-form-item label="员工编号" required>
          <el-input v-model="form.employee_no" placeholder="以 1 开头的 11 位手机号" />
        </el-form-item>
        <el-form-item label="姓名" required><el-input v-model="form.name" /></el-form-item>
        <el-form-item label="所属组别">
          <el-select v-model="form.group_id" clearable placeholder="选择组别" style="width: 100%">
            <el-option v-for="g in groups" :key="g.id" :label="`${g.code} ${g.name}`" :value="g.id" />
          </el-select>
        </el-form-item>
        <el-form-item v-if="canManageAccounts" label="关联账号">
          <el-select v-model="form.account_id" clearable placeholder="可选" style="width: 100%">
            <el-option v-for="a in accounts" :key="a.id" :label="`${a.username}（${a.display_name}）`" :value="a.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="form.remark" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { accountApi, employeeApi, masterApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('masterdata_write'))
const canManageAccounts = computed(() => auth.can('account_manage'))

const rows = ref<any[]>([])
const groups = ref<any[]>([])
const accounts = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, keyword: '', is_active: undefined as boolean | undefined })

const dialog = ref(false)
const saving = ref(false)
const editId = ref<string | null>(null)
const form = reactive<any>({ employee_no: '', name: '', group_id: undefined, account_id: undefined, remark: '', version: 0 })

function groupName(id?: string) {
  if (!id) return '—'
  const g = groups.value.find((x) => x.id === id)
  return g ? `${g.code} ${g.name}` : '—'
}
function accountName(id?: string) {
  if (!id) return '—'
  const a = accounts.value.find((x) => x.id === id)
  return a ? `${a.username}` : '—'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await employeeApi.list(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadRefs() {
  groups.value = await masterApi.all('groups')
  if (canManageAccounts.value) {
    try {
      const res = await accountApi.list({ page: 1, page_size: 200 })
      accounts.value = res.items
    } catch {
      accounts.value = []
    }
  }
}

function openCreate() {
  editId.value = null
  Object.assign(form, { employee_no: '', name: '', group_id: undefined, account_id: undefined, remark: '', version: 0 })
  dialog.value = true
}
function openEdit(row: any) {
  editId.value = row.id
  Object.assign(form, {
    employee_no: row.employee_no,
    name: row.name,
    group_id: row.group_id || undefined,
    account_id: row.account_id || undefined,
    remark: row.remark || '',
    version: row.version,
  })
  dialog.value = true
}

async function save() {
  const no = form.employee_no?.trim()
  if (!/^1\d{10}$/.test(no)) {
    ElMessage.warning('员工编号必须是以 1 开头的 11 位手机号')
    return
  }
  if (!form.name?.trim()) {
    ElMessage.warning('请填写姓名')
    return
  }
  saving.value = true
  try {
    const body: any = {
      employee_no: no,
      name: form.name.trim(),
      group_id: form.group_id ?? null,
      account_id: form.account_id ?? null,
      remark: form.remark,
    }
    if (editId.value) {
      await employeeApi.update(editId.value, { ...body, version: form.version })
    } else {
      await employeeApi.create(body)
    }
    ElMessage.success('已保存')
    dialog.value = false
    await load(editId.value ? query.page : 1)
  } finally {
    saving.value = false
  }
}

async function toggle(row: any) {
  const target = !row.is_active
  await ElMessageBox.confirm(`确定${target ? '启用' : '停用'}「${row.name}」？`, '提示', { type: 'warning' })
  await employeeApi.setStatus(row.id, target)
  ElMessage.success('操作成功')
  await load()
}

load(1)
loadRefs()
</script>
