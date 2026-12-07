<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">成品入库</h2>
      <el-button v-if="canWrite" type="primary" @click="openCreate">
        <el-icon><Plus /></el-icon>&nbsp;新增入库单
      </el-button>
    </div>

    <div class="toolbar">
      <el-select v-model="query.production_order_id" placeholder="生产单" clearable filterable style="width: 260px" @change="load(1)">
        <el-option v-for="p in productionOrders" :key="p.id" :label="`${p.order_no} ${p.style_no_snapshot}`" :value="p.id" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="inbound_no" label="入库单号" width="170" />
      <el-table-column label="生产单" min-width="200">
        <template #default="{ row }">{{ orderLabel(row.production_order_id) }}</template>
      </el-table-column>
      <el-table-column label="仓库" min-width="140">
        <template #default="{ row }">{{ warehouseLabel(row.warehouse_id) }}</template>
      </el-table-column>
      <el-table-column prop="remark" label="备注" min-width="120" />
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="row.status === 'POSTED' ? 'success' : 'info'" size="small">
            {{ row.status === 'POSTED' ? '已过账' : '草稿' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" width="170">
        <template #default="{ row }">{{ fmtTime(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="120" fixed="right">
        <template #default="{ row }">
          <el-button v-if="canWrite && row.status === 'DRAFT'" link type="primary" @click="post(row)">过账</el-button>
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

    <el-dialog v-model="dialog" title="新增成品入库单" width="860px">
      <el-form label-width="100px">
        <el-form-item label="生产单" required>
          <el-select v-model="form.productionOrderId" placeholder="选择生产单" filterable style="width: 320px" @change="onOrderChange">
            <el-option v-for="p in productionOrders" :key="p.id" :label="`${p.order_no} ${p.style_no_snapshot}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="入库仓库" required>
          <el-select v-model="form.warehouse_id" placeholder="选择仓库" style="width: 320px">
            <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="form.remark" style="width: 480px" /></el-form-item>
        <el-form-item label="入库明细" required>
          <div style="width: 100%">
            <el-table :data="form.lines" border size="small">
              <el-table-column label="颜色" width="120">
                <template #default="{ row }">{{ row.color_name_snapshot }}</template>
              </el-table-column>
              <el-table-column label="尺码" width="100">
                <template #default="{ row }">{{ row.size_name_snapshot }}</template>
              </el-table-column>
              <el-table-column label="计划数量" width="100" align="right">
                <template #default="{ row }">{{ row.plan_qty }}</template>
              </el-table-column>
              <el-table-column label="本次入库" width="160">
                <template #default="{ row }">
                  <el-input-number v-model="row.qty" :min="0" :step="1" :precision="0" controls-position="right" style="width: 130px" />
                </template>
              </el-table-column>
              <el-table-column label="超计划原因" min-width="180">
                <template #default="{ row }">
                  <el-input v-model="row.over_plan_reason" placeholder="超计划时必填" />
                </template>
              </el-table-column>
              <template #empty><span class="muted">请选择生产单</span></template>
            </el-table>
          </div>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">创建</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { finishedApi, masterApi, productionApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('finished_write'))

const warehouses = ref<any[]>([])
const productionOrders = ref<any[]>([])

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, production_order_id: undefined as string | undefined })

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({ productionOrderId: undefined, warehouse_id: undefined, remark: '', lines: [] as any[] })

function fmtTime(t?: string) {
  return t ? new Date(t).toLocaleString('zh-CN') : '-'
}
function orderLabel(id: string) {
  const p = productionOrders.value.find((x) => x.id === id)
  return p ? `${p.order_no} ${p.style_no_snapshot}` : id
}
function warehouseLabel(id: string) {
  const w = warehouses.value.find((x) => x.id === id)
  return w ? `${w.code} ${w.name}` : id
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await finishedApi.list(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

function openCreate() {
  form.productionOrderId = undefined
  form.warehouse_id = undefined
  form.remark = ''
  form.lines = []
  dialog.value = true
}

async function onOrderChange(id: string) {
  form.lines = []
  if (!id) return
  const detail = await productionApi.get(id)
  form.lines = (detail.specs || []).map((s: any) => ({
    production_order_spec_id: s.id,
    color_name_snapshot: s.color_name_snapshot,
    size_name_snapshot: s.size_name_snapshot,
    plan_qty: s.plan_qty,
    qty: 0,
    over_plan_reason: '',
  }))
}

async function save() {
  if (!form.productionOrderId) {
    ElMessage.warning('请选择生产单')
    return
  }
  if (!form.warehouse_id) {
    ElMessage.warning('请选择入库仓库')
    return
  }
  const lines = form.lines.filter((l) => Number(l.qty) > 0)
  if (lines.length === 0) {
    ElMessage.warning('请至少填写一条数量大于 0 的入库明细')
    return
  }
  for (const l of lines) {
    if (!Number.isInteger(Number(l.qty)) || Number(l.qty) <= 0) {
      ElMessage.warning('入库数量必须为正整数')
      return
    }
  }
  const body = {
    production_order_id: form.productionOrderId,
    warehouse_id: form.warehouse_id,
    remark: form.remark,
    idempotency_key: crypto.randomUUID(),
    lines: lines.map((l) => ({
      production_order_spec_id: l.production_order_spec_id,
      qty: Number(l.qty),
      over_plan_reason: l.over_plan_reason || null,
    })),
  }
  saving.value = true
  try {
    const res: any = await finishedApi.create(body)
    ElMessage.success(`入库单 ${res.inbound_no} 已创建`)
    dialog.value = false
    await load(1)
  } finally {
    saving.value = false
  }
}

async function post(row: any) {
  await ElMessageBox.confirm(`确定过账入库单「${row.inbound_no}」？`, '提示', { type: 'warning' })
  await finishedApi.post(row.id)
  ElMessage.success('已过账')
  await load()
}

async function loadRefs() {
  warehouses.value = await masterApi.all('warehouses')
  const res = await productionApi.list({ page: 1, page_size: 200 })
  productionOrders.value = res.items
}

load(1)
loadRefs()
</script>
