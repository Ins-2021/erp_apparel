<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">{{ cfg.label }}管理</h2>
      <el-button type="primary" @click="openCreate"><el-icon><Plus /></el-icon>&nbsp;新增{{ cfg.label }}</el-button>
    </div>

    <div class="toolbar">
      <el-input v-model="query.keyword" placeholder="按编号 / 名称搜索" clearable style="width: 240px" @keyup.enter="load(1)" />
      <el-select v-model="query.is_active" placeholder="状态" clearable style="width: 130px" @change="load(1)">
        <el-option label="启用" :value="true" />
        <el-option label="停用" :value="false" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="code" label="编号" width="140" />
      <el-table-column prop="name" label="名称" min-width="140" />
      <el-table-column v-if="cfg.hasUnit" prop="unit" label="计量单位" width="110" />
      <el-table-column v-if="cfg.hasSort" prop="sort_order" label="排序" width="80" />
      <el-table-column v-if="cfg.hasMain" label="主仓" width="80">
        <template #default="{ row }">
          <el-tag v-if="row.is_main" type="success" size="small">主仓</el-tag>
          <span v-else class="muted">-</span>
        </template>
      </el-table-column>
      <el-table-column v-if="cfg.hasContact" prop="contact" label="联系人" width="120" />
      <el-table-column v-if="cfg.hasContact" prop="phone" label="电话" width="140" />
      <el-table-column prop="is_active" label="状态" width="90">
        <template #default="{ row }">
          <el-tag :type="row.is_active ? 'success' : 'info'" size="small">
            {{ row.is_active ? '启用' : '停用' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="160" fixed="right">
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

    <el-dialog v-model="dialog" :title="editId ? `编辑${cfg.label}` : `新增${cfg.label}`" width="480px">
      <el-form :model="form" label-width="90px">
        <el-form-item label="编号" required>
          <el-input v-model="form.code" :disabled="!!editId && !cfg.codeMutable" :placeholder="cfg.codePlaceholder" />
        </el-form-item>
        <el-form-item label="名称" :required="cfg.nameRequired">
          <el-input v-model="form.name" />
        </el-form-item>
        <el-form-item v-if="cfg.hasUnit" label="计量单位" required>
          <el-input v-model="form.unit" placeholder="如 米 / 件 / 个" />
        </el-form-item>
        <el-form-item v-if="cfg.hasSort" label="排序">
          <el-input-number v-model="form.sort_order" :min="0" />
        </el-form-item>
        <el-form-item v-if="cfg.hasMain" label="设为主仓">
          <el-switch v-model="form.is_main" />
        </el-form-item>
        <template v-if="cfg.hasContact">
          <el-form-item label="联系人"><el-input v-model="form.contact" /></el-form-item>
          <el-form-item label="电话"><el-input v-model="form.phone" /></el-form-item>
          <el-form-item label="地址"><el-input v-model="form.address" /></el-form-item>
        </template>
        <el-form-item label="备注"><el-input v-model="form.remark" type="textarea" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">保存</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { masterApi } from '@/api'

interface KindCfg {
  label: string
  codeMutable: boolean
  nameRequired?: boolean
  hasUnit?: boolean
  hasSort?: boolean
  hasMain?: boolean
  hasContact?: boolean
  codePlaceholder?: string
}

const CFG: Record<string, KindCfg> = {
  styles: { label: '款号', codeMutable: true, nameRequired: true },
  colors: { label: '颜色', codeMutable: true, nameRequired: true },
  sizes: { label: '尺码', codeMutable: true, nameRequired: true, hasSort: true },
  processes: { label: '工序', codeMutable: true, nameRequired: true, hasSort: true },
  materials: { label: '物料', codeMutable: true, nameRequired: true, hasUnit: true },
  warehouses: { label: '仓库', codeMutable: false, nameRequired: true, hasMain: true },
  suppliers: { label: '供应商', codeMutable: false, nameRequired: true, hasContact: true },
  customers: { label: '客户', codeMutable: true, nameRequired: true, hasContact: true },
  outsource_partners: { label: '外协加工方', codeMutable: false, nameRequired: true, hasContact: true },
  groups: { label: '组别', codeMutable: true, nameRequired: true },
}

const route = useRoute()
const kind = computed(() => route.params.kind as string)
const cfg = computed<KindCfg>(() => CFG[kind.value] || { label: '资料', codeMutable: true })

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, keyword: '', is_active: undefined as boolean | undefined })

const dialog = ref(false)
const saving = ref(false)
const editId = ref<string | null>(null)
const form = reactive<any>({
  code: '',
  name: '',
  unit: '',
  sort_order: 0,
  is_main: false,
  contact: '',
  phone: '',
  address: '',
  remark: '',
  version: 0,
})

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await masterApi.list(kind.value, query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

function resetForm() {
  Object.assign(form, {
    code: '',
    name: '',
    unit: '',
    sort_order: 0,
    is_main: false,
    contact: '',
    phone: '',
    address: '',
    remark: '',
    version: 0,
  })
}

function openCreate() {
  resetForm()
  editId.value = null
  dialog.value = true
}

function openEdit(row: any) {
  resetForm()
  editId.value = row.id
  Object.assign(form, {
    code: row.code || '',
    name: row.name || '',
    unit: row.unit || '',
    sort_order: row.sort_order ?? 0,
    is_main: !!row.is_main,
    contact: row.contact || '',
    phone: row.phone || '',
    address: row.address || '',
    remark: row.remark || '',
    version: row.version ?? 0,
  })
  dialog.value = true
}

async function save() {
  if (!form.code?.trim()) {
    ElMessage.warning('请填写编号')
    return
  }
  if (cfg.value.nameRequired && !form.name?.trim()) {
    ElMessage.warning('请填写名称')
    return
  }
  if (cfg.value.hasUnit && !form.unit?.trim()) {
    ElMessage.warning('材料必须填写计量单位')
    return
  }
  saving.value = true
  try {
    const base: any = { code: form.code.trim(), name: form.name?.trim() || undefined, remark: form.remark }
    if (cfg.value.hasUnit) base.unit = form.unit.trim()
    if (cfg.value.hasSort) base.sort_order = form.sort_order
    if (cfg.value.hasMain) base.is_main = form.is_main
    if (cfg.value.hasContact) {
      base.contact = form.contact
      base.phone = form.phone
      base.address = form.address
    }
    if (editId.value) {
      await masterApi.update(kind.value, editId.value, { ...base, version: form.version })
      ElMessage.success('已保存')
    } else {
      await masterApi.create(kind.value, base)
      ElMessage.success('已新增')
    }
    dialog.value = false
    await load(editId.value ? query.page : 1)
  } finally {
    saving.value = false
  }
}

async function toggle(row: any) {
  const target = !row.is_active
  await ElMessageBox.confirm(`确定${target ? '启用' : '停用'}「${row.name || row.code}」？`, '提示', {
    type: 'warning',
  })
  await masterApi.setStatus(kind.value, row.id, target)
  ElMessage.success('操作成功')
  await load()
}

watch(kind, () => {
  query.keyword = ''
  query.is_active = undefined
  load(1)
})
load(1)
</script>
