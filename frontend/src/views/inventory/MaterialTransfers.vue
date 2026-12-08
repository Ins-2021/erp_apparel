<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索调拨单号"
        clearable
        style="width: 220px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select
        v-model="status"
        placeholder="全部状态"
        clearable
        style="width: 160px"
        @change="reload"
      >
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已过账" value="POSTED" />
        <el-option label="已取消" value="CANCELLED" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button
        v-if="auth.has('manage_inventory')"
        type="primary"
        :icon="Plus"
        @click="openCreate"
      >
        新增调拨
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="transfer_no" label="调拨单号" min-width="150" />
      <el-table-column prop="from_warehouse_name" label="源仓库" min-width="120" />
      <el-table-column prop="to_warehouse_name" label="目标仓库" min-width="120" />
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusLabel(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="220" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="detail(row)">详情</el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_inventory')"
            size="small"
            type="primary"
            @click="post(row)"
          >
            过账
          </el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_inventory')"
            size="small"
            type="danger"
            @click="cancel(row)"
          >
            取消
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

    <el-dialog v-model="dialog" title="新增材料调拨" width="760px">
      <el-form :model="form" label-width="90px">
        <el-row :gutter="12">
          <el-col :span="12">
            <el-form-item label="源仓库" required>
              <el-select v-model="form.from_warehouse_id" filterable style="width: 100%" placeholder="选择源仓库">
                <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
              </el-select>
            </el-form-item>
          </el-col>
          <el-col :span="12">
            <el-form-item label="目标仓库" required>
              <el-select v-model="form.to_warehouse_id" filterable style="width: 100%" placeholder="选择目标仓库">
                <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
              </el-select>
            </el-form-item>
          </el-col>
        </el-row>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>调拨明细</b>
        <el-button size="small" :icon="Plus" @click="addLine">添加明细</el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="物料" min-width="240">
          <template #default="{ row }">
            <el-select v-model="row.material_id" filterable style="width: 100%" placeholder="选择物料">
              <el-option
                v-for="m in materials"
                :key="m.id"
                :label="`${m.code} ${m.name}`"
                :value="m.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="160">
          <template #default="{ row }">
            <el-input v-model="row.qty" placeholder="数量" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">
              删除
            </el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请添加调拨明细" /></template>
      </el-table>

      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>

    <el-drawer v-model="drawer" title="调拨单详情" size="640px">
      <el-descriptions :column="2" border v-if="current">
        <el-descriptions-item label="单号">{{ current.transfer_no }}</el-descriptions-item>
        <el-descriptions-item label="状态">
          <el-tag :type="statusType(current.status)" size="small">{{ statusLabel(current.status) }}</el-tag>
        </el-descriptions-item>
        <el-descriptions-item label="源仓库">{{ current.from_warehouse_name }}</el-descriptions-item>
        <el-descriptions-item label="目标仓库">{{ current.to_warehouse_name }}</el-descriptions-item>
        <el-descriptions-item label="备注" :span="2">{{ current.remark || '-' }}</el-descriptions-item>
        <el-descriptions-item label="创建时间">{{ fmt(current.created_at) }}</el-descriptions-item>
        <el-descriptions-item label="过账时间">{{ fmt(current.posted_at) }}</el-descriptions-item>
      </el-descriptions>
      <h3 class="section-title">明细</h3>
      <el-table :data="current?.lines || []" border stripe>
        <el-table-column prop="material_code" label="物料编号" min-width="130" />
        <el-table-column prop="material_name" label="物料名称" min-width="150" />
        <el-table-column label="数量" width="120">
          <template #default="{ row }">{{ row.qty }}</template>
        </el-table-column>
        <template #empty><el-empty description="暂无明细" /></template>
      </el-table>
    </el-drawer>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search, Refresh } from '@element-plus/icons-vue'
import { inventoryApi, masterApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const status = ref('')
const loading = ref(false)

const warehouses = ref<any[]>([])
const materials = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  from_warehouse_id: null,
  to_warehouse_id: null,
  remark: '',
  lines: [] as any[],
})

const drawer = ref(false)
const current = ref<any>(null)

function fmt(v: any) {
  if (!v) return '-'
  return new Date(v).toLocaleString('zh-CN', { hour12: false })
}
function statusLabel(s: string) {
  return s === 'DRAFT' ? '草稿' : s === 'POSTED' ? '已过账' : s === 'CANCELLED' ? '已取消' : s
}
function statusType(s: string) {
  return s === 'POSTED' ? 'success' : s === 'CANCELLED' ? 'danger' : 'info'
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await inventoryApi.transfers({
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

function addLine() {
  form.lines.push({ material_id: null, qty: '' })
}

async function openCreate() {
  form.from_warehouse_id = null
  form.to_warehouse_id = null
  form.remark = ''
  form.lines = [{ material_id: null, qty: '' }]
  try {
    if (!warehouses.value.length) warehouses.value = await masterApi.all('warehouses')
    if (!materials.value.length) materials.value = await masterApi.all('materials')
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.from_warehouse_id || !form.to_warehouse_id) {
    ElMessage.warning('请选择源仓库与目标仓库')
    return
  }
  if (form.from_warehouse_id === form.to_warehouse_id) {
    ElMessage.warning('源仓库与目标仓库不能相同')
    return
  }
  const lines = (form.lines || [])
    .filter((l: any) => l.material_id)
    .map((l: any) => ({ material_id: l.material_id, qty: l.qty }))
  if (!lines.length) {
    ElMessage.warning('请至少录入一条调拨明细')
    return
  }
  for (const l of lines) {
    if (l.qty === '' || l.qty === null || Number(l.qty) <= 0) {
      ElMessage.warning('调拨数量必须大于 0')
      return
    }
  }
  saving.value = true
  try {
    await inventoryApi.createTransfer({
      from_warehouse_id: form.from_warehouse_id,
      to_warehouse_id: form.to_warehouse_id,
      remark: form.remark || undefined,
      lines,
    })
    ElMessage.success('已创建调拨单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

async function detail(row: any) {
  current.value = await inventoryApi.getTransfer(row.id)
  drawer.value = true
}

async function post(row: any) {
  try {
    await ElMessageBox.confirm(`确认过账调拨单 ${row.transfer_no}？过账后将更新库存。`, '提示', {
      type: 'warning',
    })
  } catch {
    return
  }
  await inventoryApi.postTransfer(row.id)
  ElMessage.success('已过账')
  await reload()
}

async function cancel(row: any) {
  try {
    await ElMessageBox.confirm(`确认取消调拨单 ${row.transfer_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await inventoryApi.cancelTransfer(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    warehouses.value = await masterApi.all('warehouses')
    materials.value = await masterApi.all('materials')
  } catch {
    /* ignore */
  }
  await reload()
})
</script>

<style scoped>
.line-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin: 8px 0 10px;
}
.section-title {
  margin: 20px 0 12px;
  font-size: 15px;
}
</style>
