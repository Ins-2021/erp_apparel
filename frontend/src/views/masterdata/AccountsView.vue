<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">账号与角色</h2>
      <el-button type="primary" @click="openCreate"><el-icon><Plus /></el-icon>&nbsp;新增账号</el-button>
    </div>

    <div class="toolbar">
      <el-input v-model="query.keyword" placeholder="按用户名 / 姓名搜索" clearable style="width: 240px" @keyup.enter="load(1)" />
      <el-select v-model="query.is_active" placeholder="状态" clearable style="width: 130px" @change="load(1)">
        <el-option label="启用" :value="true" />
        <el-option label="停用" :value="false" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="username" label="用户名" width="150" />
      <el-table-column prop="display_name" label="姓名" min-width="120" />
      <el-table-column label="角色" min-width="200">
        <template #default="{ row }">
          <el-tag v-for="r in row._roles" :key="r" size="small" class="tag" effect="plain">{{ roleName(r) }}</el-tag>
          <span v-if="!row._roles?.length" class="muted">—</span>
        </template>
      </el-table-column>
      <el-table-column label="首次改密" width="100">
        <template #default="{ row }">
          <el-tag v-if="row.must_change_password" type="warning" size="small">待修改</el-tag>
          <span v-else class="muted">已改</span>
        </template>
      </el-table-column>
      <el-table-column label="状态" width="90">
        <template #default="{ row }">
          <el-tag :type="row.is_active ? 'success' : 'info'" size="small">{{ row.is_active ? '启用' : '停用' }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="300" fixed="right">
        <template #default="{ row }">
          <el-button link type="primary" @click="openRoles(row)">角色</el-button>
          <el-button link type="primary" @click="openGroups(row)">组别</el-button>
          <el-button link type="primary" @click="openReset(row)">重置密码</el-button>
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

    <!-- 新增账号 -->
    <el-dialog v-model="createDialog" title="新增账号" width="480px">
      <el-form :model="createForm" label-width="90px">
        <el-form-item label="用户名" required><el-input v-model="createForm.username" /></el-form-item>
        <el-form-item label="姓名" required><el-input v-model="createForm.display_name" /></el-form-item>
        <el-form-item label="初始密码" required>
          <el-input v-model="createForm.initial_password" placeholder="至少 8 个字符" />
        </el-form-item>
        <el-form-item label="角色">
          <el-select v-model="createForm.roles" multiple style="width: 100%">
            <el-option v-for="r in roles" :key="r.code" :label="`${r.name}（${r.code}）`" :value="r.code" />
          </el-select>
        </el-form-item>
        <el-form-item label="组别">
          <el-select v-model="createForm.groups" multiple style="width: 100%">
            <el-option v-for="g in groups" :key="g.id" :label="`${g.code} ${g.name}`" :value="g.id" />
          </el-select>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="createDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="create">创建</el-button>
      </template>
    </el-dialog>

    <!-- 设置角色 -->
    <el-dialog v-model="rolesDialog" title="设置角色" width="460px">
      <el-select v-model="editRoles" multiple style="width: 100%">
        <el-option v-for="r in roles" :key="r.code" :label="`${r.name}（${r.code}）`" :value="r.code" />
      </el-select>
      <p class="muted tip">一个账号可拥有多个角色，权限按授权合并；服务端仍会分别校验数据范围。</p>
      <template #footer>
        <el-button @click="rolesDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveRoles">保存</el-button>
      </template>
    </el-dialog>

    <!-- 设置组别 -->
    <el-dialog v-model="groupsDialog" title="设置组别" width="460px">
      <el-select v-model="editGroups" multiple style="width: 100%">
        <el-option v-for="g in groups" :key="g.id" :label="`${g.code} ${g.name}`" :value="g.id" />
      </el-select>
      <template #footer>
        <el-button @click="groupsDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveGroups">保存</el-button>
      </template>
    </el-dialog>

    <!-- 重置密码 -->
    <el-dialog v-model="resetDialog" title="重置密码" width="420px">
      <el-form label-width="90px">
        <el-form-item label="新密码" required>
          <el-input v-model="resetPasswordValue" placeholder="至少 8 个字符" />
        </el-form-item>
      </el-form>
      <p class="muted tip">重置后目标账号需在首次登录时修改初始密码。</p>
      <template #footer>
        <el-button @click="resetDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveReset">确认重置</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { accountApi, masterApi } from '@/api'

const roles = ref<any[]>([])
const groups = ref<any[]>([])
const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const saving = ref(false)
const query = reactive({ page: 1, page_size: 20, keyword: '', is_active: undefined as boolean | undefined })

const ROLE_NAMES: Record<string, string> = {
  ADMIN: '系统管理员',
  PROD_MANAGER: '生产主管',
  TEAM_LEADER: '组长',
  WORKER: '工人',
  FINANCE: '财务',
}
function roleName(r: string) {
  return ROLE_NAMES[r] || r
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await accountApi.list(query)
    // 详情接口返回角色；列表接口不含角色，逐条补全
    const detailed = await Promise.all(
      res.items.map(async (a: any) => {
        try {
          const d = await accountApi.get(a.id)
          return { ...a, _roles: d.roles || [], _groups: d.groups || [] }
        } catch {
          return { ...a, _roles: [], _groups: [] }
        }
      }),
    )
    rows.value = detailed
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadRefs() {
  roles.value = await accountApi.roles()
  groups.value = await masterApi.all('groups')
}

// 新增
const createDialog = ref(false)
const createForm = reactive<any>({ username: '', display_name: '', initial_password: '', roles: [], groups: [] })
function openCreate() {
  Object.assign(createForm, { username: '', display_name: '', initial_password: '', roles: [], groups: [] })
  createDialog.value = true
}
async function create() {
  if (!createForm.username.trim() || !createForm.display_name.trim()) {
    ElMessage.warning('请填写用户名与姓名')
    return
  }
  if (createForm.initial_password.length < 8) {
    ElMessage.warning('初始密码至少 8 个字符')
    return
  }
  saving.value = true
  try {
    await accountApi.create({
      username: createForm.username.trim(),
      display_name: createForm.display_name.trim(),
      initial_password: createForm.initial_password,
      roles: createForm.roles,
      groups: createForm.groups,
    })
    ElMessage.success('账号已创建')
    createDialog.value = false
    await load(1)
  } finally {
    saving.value = false
  }
}

// 角色
const rolesDialog = ref(false)
const editRoles = ref<string[]>([])
const curId = ref<string>('')
function openRoles(row: any) {
  curId.value = row.id
  editRoles.value = [...(row._roles || [])]
  rolesDialog.value = true
}
async function saveRoles() {
  saving.value = true
  try {
    await accountApi.setRoles(curId.value, editRoles.value)
    ElMessage.success('角色已更新')
    rolesDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

// 组别
const groupsDialog = ref(false)
const editGroups = ref<string[]>([])
function openGroups(row: any) {
  curId.value = row.id
  editGroups.value = [...(row._groups || [])]
  groupsDialog.value = true
}
async function saveGroups() {
  saving.value = true
  try {
    await accountApi.setGroups(curId.value, editGroups.value)
    ElMessage.success('组别已更新')
    groupsDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

// 重置密码
const resetDialog = ref(false)
const resetPasswordValue = ref('')
function openReset(row: any) {
  curId.value = row.id
  resetPasswordValue.value = ''
  resetDialog.value = true
}
async function saveReset() {
  if (resetPasswordValue.value.length < 8) {
    ElMessage.warning('新密码至少 8 个字符')
    return
  }
  saving.value = true
  try {
    await accountApi.resetPassword(curId.value, resetPasswordValue.value)
    ElMessage.success('密码已重置')
    resetDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

async function toggle(row: any) {
  const target = !row.is_active
  await ElMessageBox.confirm(`确定${target ? '启用' : '停用'}账号「${row.username}」？`, '提示', { type: 'warning' })
  try {
    await accountApi.setStatus(row.id, { is_active: target })
    ElMessage.success('操作成功')
    await load()
  } catch {
    /* 例如最后一个管理员保护会被服务端拒绝 */
  }
}

load(1)
loadRefs()
</script>

<style scoped>
.tag {
  margin-right: 4px;
}
.tip {
  font-size: 12px;
  margin: 8px 0 0;
}
</style>
