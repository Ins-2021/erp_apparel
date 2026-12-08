<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索用户名/显示名称"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_account')" type="primary" :icon="Plus" @click="openCreate">
        新增账号
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="username" label="用户名" min-width="140" />
      <el-table-column prop="display_name" label="显示名称" min-width="140" />
      <el-table-column label="角色" min-width="200">
        <template #default="{ row }">
          <el-tag
            v-for="r in row.roles"
            :key="r"
            size="small"
            type="primary"
            style="margin-right: 4px"
          >
            {{ roleLabel(r) }}
          </el-tag>
          <span v-if="!row.roles || row.roles.length === 0" class="muted">无</span>
        </template>
      </el-table-column>
      <el-table-column label="是否启用" width="110">
        <template #default="{ row }">
          <el-tag :type="row.is_active ? 'success' : 'info'" size="small">
            {{ row.is_active ? '启用' : '停用' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="是否需改密" width="120">
        <template #default="{ row }">
          <el-tag :type="row.must_change_password ? 'warning' : 'info'" size="small">
            {{ row.must_change_password ? '需改密' : '正常' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="250" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="openEdit(row)">编辑</el-button>
          <el-button size="small" @click="resetPassword(row)">重置密码</el-button>
          <el-button
            size="small"
            :type="row.is_active ? 'warning' : 'success'"
            @click="toggle(row)"
          >
            {{ row.is_active ? '停用' : '启用' }}
          </el-button>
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

    <el-dialog v-model="dialog" :title="editing ? '编辑账号' : '新增账号'" width="520px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="用户名" required>
          <el-input v-model="form.username" :disabled="!!editing" placeholder="至少 3 个字符" />
        </el-form-item>
        <el-form-item v-if="!editing" label="初始密码" required>
          <el-input v-model="form.password" type="password" show-password placeholder="请输入初始密码" />
        </el-form-item>
        <el-form-item label="显示名称" required>
          <el-input v-model="form.display_name" />
        </el-form-item>
        <el-form-item v-if="editing" label="启用状态">
          <el-switch v-model="form.is_active" />
        </el-form-item>
        <el-form-item label="角色" required>
          <el-select v-model="form.roles" multiple filterable style="width: 100%" placeholder="请选择角色">
            <el-option v-for="o in roleOptions" :key="o.code" :label="o.label" :value="o.code" />
          </el-select>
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
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search } from '@element-plus/icons-vue'
import { accountApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const ROLE_LABELS: Record<string, string> = {
  ADMIN: '管理员',
  PROD_MANAGER: '生产主管',
  TEAM_LEADER: '组长',
  WORKER: '工人',
  FINANCE: '财务',
}

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const loading = ref(false)

const roleOptions = ref<any[]>([])

const dialog = ref(false)
const editing = ref<any>(null)
const saving = ref(false)
const form = reactive<any>({ username: '', password: '', display_name: '', roles: [], is_active: true })

function roleLabel(code: string) {
  return ROLE_LABELS[code] || code
}
function fmt(t: string) {
  if (!t) return '-'
  return new Date(t).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false })
}

async function reload() {
  loading.value = true
  try {
    const r = await accountApi.list({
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
  editing.value = null
  form.username = ''
  form.password = ''
  form.display_name = ''
  form.roles = []
  form.is_active = true
  dialog.value = true
}

function openEdit(row: any) {
  editing.value = row
  form.username = row.username
  form.password = ''
  form.display_name = row.display_name
  form.roles = [...(row.roles || [])]
  form.is_active = row.is_active
  dialog.value = true
}

async function save() {
  if (!editing.value) {
    if (!form.username || form.username.trim().length < 3)
      return ElMessage.warning('用户名至少 3 个字符')
    if (!form.password) return ElMessage.warning('请填写初始密码')
  }
  if (!form.display_name.trim()) return ElMessage.warning('请填写显示名称')
  if (form.roles.length === 0) return ElMessage.warning('请至少选择一个角色')
  saving.value = true
  try {
    if (editing.value) {
      await accountApi.update(editing.value.id, {
        display_name: form.display_name.trim(),
        is_active: form.is_active,
        roles: form.roles,
      })
      ElMessage.success('已更新账号')
    } else {
      await accountApi.create({
        username: form.username.trim(),
        password: form.password,
        display_name: form.display_name.trim(),
        roles: form.roles,
      })
      ElMessage.success('已新增账号')
    }
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

async function resetPassword(row: any) {
  try {
    const { value } = await ElMessageBox.prompt(
      `为账号「${row.username}」设置新密码，重置后该用户下次登录须修改密码`,
      '重置密码',
      {
        inputType: 'password',
        inputPlaceholder: '请输入新密码',
        confirmButtonText: '确认重置',
        cancelButtonText: '取消',
      },
    )
    if (!value) {
      ElMessage.warning('密码不能为空')
      return
    }
    await accountApi.resetPassword(row.id, value)
    ElMessage.success('已重置密码')
    await reload()
  } catch {
    /* 用户取消 */
  }
}

async function toggle(row: any) {
  try {
    await ElMessageBox.confirm(
      `确认${row.is_active ? '停用' : '启用'}账号「${row.username}」？`,
      '提示',
      { type: 'warning' },
    )
  } catch {
    return
  }
  await accountApi.update(row.id, { is_active: !row.is_active })
  ElMessage.success('已切换状态')
  await reload()
}

onMounted(async () => {
  try {
    const rs = await accountApi.roles()
    roleOptions.value = rs.map((r) => ({ code: r.code, label: r.name || roleLabel(r.code) }))
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
