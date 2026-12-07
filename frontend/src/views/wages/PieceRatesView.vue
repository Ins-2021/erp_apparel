<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">计件单价</h2>
      <el-button v-if="canWrite" type="primary" @click="openCreate">
        <el-icon><Plus /></el-icon>&nbsp;新增单价
      </el-button>
    </div>

    <div class="toolbar">
      <el-select v-model="query.style_id" filterable clearable placeholder="款号" style="width: 200px" @change="load(1)">
        <el-option v-for="s in styles" :key="s.id" :label="`${s.code} ${s.name}`" :value="s.id" />
      </el-select>
      <el-select
        v-model="query.process_id"
        filterable
        clearable
        placeholder="工序"
        style="width: 200px"
        @change="load(1)"
      >
        <el-option v-for="p in processes" :key="p.id" :label="`${p.code} ${p.name}`" :value="p.id" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column label="款号" min-width="160">
        <template #default="{ row }">{{ styleName(row.style_id) }}</template>
      </el-table-column>
      <el-table-column label="工序" min-width="150">
        <template #default="{ row }">{{ processName(row.process_id) }}</template>
      </el-table-column>
      <el-table-column prop="amount" label="单价" width="120" class-name="num" />
      <el-table-column label="生效时间" width="170">
        <template #default="{ row }">{{ fmtDateTime(row.effective_from) }}</template>
      </el-table-column>
      <el-table-column label="零元确认" width="100">
        <template #default="{ row }">
          <el-tag v-if="row.zero_confirmed" type="warning" size="small">已确认</el-tag>
          <span v-else class="muted">—</span>
        </template>
      </el-table-column>
      <el-table-column prop="remark" label="备注" min-width="120">
        <template #default="{ row }">{{ row.remark || '—' }}</template>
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

    <el-dialog v-model="dialog" title="新增计件单价" width="480px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="款号" required>
          <el-select v-model="form.style_id" filterable placeholder="选择款号" style="width: 100%">
            <el-option v-for="s in styles" :key="s.id" :label="`${s.code} ${s.name}`" :value="s.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="工序" required>
          <el-select v-model="form.process_id" filterable placeholder="选择工序" style="width: 100%">
            <el-option v-for="p in processes" :key="p.id" :label="`${p.code} ${p.name}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="单价" required>
          <el-input v-model="form.amount" placeholder="如 0.2500（最多 4 位小数）" />
        </el-form-item>
        <el-form-item v-if="isZero" label="零元确认" required>
          <el-checkbox v-model="form.zero_confirmed">我确认该工序单价为 0 元</el-checkbox>
        </el-form-item>
        <el-form-item label="生效时间" required>
          <el-date-picker
            v-model="form.effective_from"
            type="datetime"
            placeholder="选择生效时间"
            style="width: 100%"
          />
        </el-form-item>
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
import { computed, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { masterApi, wageApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('wage_manage'))

const rows = ref<any[]>([])
const styles = ref<any[]>([])
const processes = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({
  page: 1,
  page_size: 20,
  style_id: undefined as string | undefined,
  process_id: undefined as string | undefined,
})

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  style_id: undefined,
  process_id: undefined,
  amount: '',
  effective_from: undefined,
  zero_confirmed: false,
  remark: '',
})

const isZero = computed(() => String(form.amount).trim() === '0' || Number(form.amount) === 0)

function fmtDateTime(v?: string) {
  return v ? v.replace('T', ' ').slice(0, 19) : '—'
}
function styleName(id?: string) {
  const s = styles.value.find((x) => x.id === id)
  return s ? `${s.code} ${s.name}` : '—'
}
function processName(id?: string) {
  const p = processes.value.find((x) => x.id === id)
  return p ? `${p.code} ${p.name}` : '—'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await wageApi.rates(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadRefs() {
  styles.value = await masterApi.all('styles')
  processes.value = await masterApi.all('processes')
}

function openCreate() {
  Object.assign(form, {
    style_id: undefined,
    process_id: undefined,
    amount: '',
    effective_from: undefined,
    zero_confirmed: false,
    remark: '',
  })
  dialog.value = true
}

async function save() {
  if (!form.style_id || !form.process_id) {
    ElMessage.warning('请选择款号与工序')
    return
  }
  const amount = String(form.amount).trim()
  if (!amount) {
    ElMessage.warning('请填写单价')
    return
  }
  if (isZero.value && !form.zero_confirmed) {
    ElMessage.warning('零元单价须明确确认')
    return
  }
  if (!form.effective_from) {
    ElMessage.warning('请选择生效时间')
    return
  }
  saving.value = true
  try {
    await wageApi.createRate({
      style_id: form.style_id,
      process_id: form.process_id,
      amount,
      effective_from: new Date(form.effective_from).toISOString(),
      zero_confirmed: form.zero_confirmed,
      remark: form.remark,
    })
    ElMessage.success('已保存')
    dialog.value = false
    await load(1)
  } finally {
    saving.value = false
  }
}

load(1)
loadRefs()
</script>
