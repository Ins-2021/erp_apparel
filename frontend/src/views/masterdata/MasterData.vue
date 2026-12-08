<template>
  <div class="page-card">
    <el-tabs v-model="kind" @tab-change="onTabChange">
      <el-tab-pane v-for="k in KINDS" :key="k.kind" :label="k.label" :name="k.kind" />
    </el-tabs>

    <div class="toolbar">
      <el-input v-model="keyword" placeholder="搜索编号/名称" clearable style="width: 240px" @change="reload">
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-checkbox v-model="includeInactive" @change="reload">包含停用</el-checkbox>
      <div class="spacer" />
      <el-button type="primary" :icon="Plus" @click="openCreate">新增{{ schema?.label }}</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column
        v-for="f in schema?.fields"
        :key="f.key"
        :label="f.label"
        :min-width="f.key === 'name' || f.key === 'style_no' ? 140 : 110"
      >
        <template #default="{ row }">
          <template v-if="f.type === 'bool'">
            <el-tag :type="row[f.key] ? 'success' : 'info'" size="small">
              {{ row[f.key] ? '启用' : '停用' }}
            </el-tag>
          </template>
          <template v-else-if="f.type === 'select'">
            {{ labelOf(f.source!, row[f.key]) }}
          </template>
          <template v-else-if="f.type === 'account'">
            {{ accountLabel(row[f.key]) }}
          </template>
          <template v-else>{{ row[f.key] ?? '-' }}</template>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="170" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="openEdit(row)">编辑</el-button>
          <el-button size="small" :type="row.is_active ? 'warning' : 'success'" @click="toggle(row)">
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

    <el-dialog v-model="dialog" :title="editing ? '编辑' : '新增' + (schema?.label || '')" width="560px">
      <el-form :model="form" label-width="140px">
        <el-form-item v-for="f in schema?.fields" :key="f.key" :label="f.label" :required="f.required">
          <el-switch v-if="f.type === 'bool'" v-model="form[f.key]" />
          <el-input-number
            v-else-if="f.type === 'number'"
            v-model="form[f.key]"
            :controls="false"
            style="width: 100%"
          />
          <el-input v-else-if="f.type === 'decimal'" v-model="form[f.key]" placeholder="金额，如 2.50" />
          <el-select
            v-else-if="f.type === 'select'"
            v-model="form[f.key]"
            clearable
            filterable
            style="width: 100%"
          >
            <el-option
              v-for="o in optionsOf(f.source!)"
              :key="o.id"
              :label="`${o.code || o.style_no || o.employee_no} ${o.name}`"
              :value="o.id"
            />
          </el-select>
          <el-select
            v-else-if="f.type === 'account'"
            v-model="form[f.key]"
            clearable
            filterable
            style="width: 100%"
            placeholder="可留空"
          >
            <el-option v-for="a in accounts" :key="a.id" :label="a.display_name + ' (' + a.username + ')'" :value="a.id" />
          </el-select>
          <el-input v-else v-model="form[f.key]" />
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
import { reactive, ref, watch, onMounted } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus, Search } from '@element-plus/icons-vue'
import { masterApi, accountApi } from '@/api'
import { KINDS, kindSchema } from '@/masterdata-schema'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const kind = ref(KINDS[0].kind)
const schema = ref(kindSchema(KINDS[0].kind))
const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const includeInactive = ref(false)
const loading = ref(false)

const dialog = ref(false)
const editing = ref<any>(null)
const saving = ref(false)
const form = reactive<Record<string, any>>({})

const selectOptions = reactive<Record<string, any[]>>({})
const accounts = ref<any[]>([])

function optionsOf(source: string) {
  return selectOptions[source] || []
}
function labelOf(source: string, id: string) {
  if (!id) return '-'
  const o = (selectOptions[source] || []).find((x) => x.id === id)
  return o ? `${o.code || o.style_no || o.employee_no || ''} ${o.name}` : id
}
function accountLabel(id: string) {
  if (!id) return '-'
  const a = accounts.value.find((x) => x.id === id)
  return a ? a.display_name : id
}

async function reload() {
  loading.value = true
  try {
    const r = await masterApi.list(kind.value, {
      page: page.value,
      page_size: pageSize.value,
      keyword: keyword.value || undefined,
      include_inactive: includeInactive.value || undefined,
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

async function onTabChange() {
  schema.value = kindSchema(kind.value)
  page.value = 1
  keyword.value = ''
  await reload()
}

async function ensureOptions() {
  if (!schema.value) return
  for (const f of schema.value.fields) {
    if (f.type === 'select' && f.source && !selectOptions[f.source]) {
      selectOptions[f.source] = await masterApi.all(f.source)
    }
  }
}

function openCreate() {
  editing.value = null
  for (const k in form) delete form[k]
  schema.value?.fields.forEach((f) => {
    form[f.key] = f.type === 'bool' ? true : null
  })
  dialog.value = true
}

function openEdit(row: any) {
  editing.value = row
  for (const k in form) delete form[k]
  schema.value?.fields.forEach((f) => {
    form[f.key] = row[f.key]
  })
  dialog.value = true
}

async function save() {
  saving.value = true
  try {
    const body: Record<string, any> = {}
    for (const f of schema.value!.fields) {
      const v = form[f.key]
      if (v === null || v === undefined || v === '') continue
      body[f.key] = v
    }
    if (editing.value) {
      await masterApi.update(kind.value, editing.value.id, body)
      ElMessage.success('已更新')
    } else {
      await masterApi.create(kind.value, body)
      ElMessage.success('已新增')
    }
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

async function toggle(row: any) {
  await masterApi.toggle(kind.value, row.id)
  ElMessage.success('已切换状态')
  await reload()
}

watch(kind, () => {})

onMounted(async () => {
  if (auth.has('manage_account')) {
    try {
      const r = await accountApi.list({ page: 1, page_size: 500 })
      accounts.value = r.items
    } catch {
      /* ignore */
    }
  }
  await ensureOptions()
  await reload()
})
</script>
