<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">采购订单</h2>
      <el-button v-if="canWrite" type="primary" @click="openCreate">
        <el-icon><Plus /></el-icon>&nbsp;新增采购订单
      </el-button>
    </div>

    <div class="toolbar">
      <el-select v-model="query.status" placeholder="状态" clearable style="width: 150px" @change="load(1)">
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已确认" value="CONFIRMED" />
        <el-option label="已关闭" value="CLOSED" />
      </el-select>
      <el-select v-model="query.supplier_id" placeholder="供应商" clearable filterable style="width: 220px" @change="load(1)">
        <el-option v-for="s in suppliers" :key="s.id" :label="`${s.code} ${s.name}`" :value="s.id" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="订单号" width="170" />
      <el-table-column prop="supplier_name_snapshot" label="供应商" min-width="150" />
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column prop="remark" label="备注" min-width="140" />
      <el-table-column label="创建时间" width="170">
        <template #default="{ row }">{{ fmtTime(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="220" fixed="right">
        <template #default="{ row }">
          <el-button link type="primary" @click="openDetail(row)">详情</el-button>
          <el-button v-if="canWrite && row.status === 'DRAFT'" link type="success" @click="confirm(row)">确认</el-button>
          <el-button v-if="canWrite && row.status === 'CONFIRMED'" link type="warning" @click="close(row)">关闭</el-button>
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

    <el-dialog v-model="dialog" title="新增采购订单" width="820px">
      <el-form :model="form" label-width="90px">
        <el-form-item label="供应商" required>
          <el-select v-model="form.supplier_id" placeholder="选择供应商" filterable style="width: 320px">
            <el-option v-for="s in suppliers" :key="s.id" :label="`${s.code} ${s.name}`" :value="s.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="form.remark" style="width: 480px" /></el-form-item>
        <el-form-item label="采购明细" required>
          <div style="width: 100%">
            <el-table :data="form.lines" border size="small">
              <el-table-column label="物料" min-width="220">
                <template #default="{ row }">
                  <el-select v-model="row.material_id" placeholder="选择物料" filterable style="width: 100%" @change="(val: any) => onMaterialChange(row, val)">
                    <el-option v-for="m in materials" :key="m.id" :label="`${m.code} ${m.name}`" :value="m.id" />
                  </el-select>
                </template>
              </el-table-column>
              <el-table-column label="单位" width="90">
                <template #default="{ row }">{{ row.unit || '-' }}</template>
              </el-table-column>
              <el-table-column label="订购数量" width="140">
                <template #default="{ row }"><el-input v-model="row.order_qty" placeholder="数量" /></template>
              </el-table-column>
              <el-table-column label="采购单价" width="140">
                <template #default="{ row }"><el-input v-model="row.unit_price" placeholder="最多4位小数" /></template>
              </el-table-column>
              <el-table-column label="操作" width="80">
                <template #default="{ $index }">
                  <el-button link type="danger" @click="form.lines.splice($index, 1)">删除</el-button>
                </template>
              </el-table-column>
            </el-table>
            <el-button style="margin-top: 8px" @click="addLine"><el-icon><Plus /></el-icon>&nbsp;添加明细</el-button>
          </div>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">创建</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="detailDialog" title="采购订单详情" width="820px">
      <template v-if="detail">
        <el-descriptions :column="2" border style="margin-bottom: 12px">
          <el-descriptions-item label="订单号">{{ detail.order_no }}</el-descriptions-item>
          <el-descriptions-item label="供应商">{{ detail.supplier_name_snapshot }}</el-descriptions-item>
          <el-descriptions-item label="状态">{{ statusText(detail.status) }}</el-descriptions-item>
          <el-descriptions-item label="创建时间">{{ fmtTime(detail.created_at) }}</el-descriptions-item>
          <el-descriptions-item label="备注" :span="2">{{ detail.remark }}</el-descriptions-item>
        </el-descriptions>
        <el-table :data="detail.lines" border stripe size="small">
          <el-table-column prop="material_code_snapshot" label="物料编号" width="140" />
          <el-table-column prop="material_name_snapshot" label="物料名称" min-width="140" />
          <el-table-column prop="unit_snapshot" label="单位" width="80" />
          <el-table-column prop="order_qty" label="订购数量" width="110" align="right" />
          <el-table-column prop="unit_price" label="采购单价" width="110" align="right" />
          <el-table-column prop="received_qty" label="已收货" width="100" align="right" />
        </el-table>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { masterApi, purchaseApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('purchase_write'))

const suppliers = ref<any[]>([])
const materials = ref<any[]>([])

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, status: undefined as string | undefined, supplier_id: undefined as string | undefined })

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({ supplier_id: undefined, remark: '', lines: [] as any[] })

const detailDialog = ref(false)
const detail = ref<any>(null)

function fmtTime(t?: string) {
  return t ? new Date(t).toLocaleString('zh-CN') : '-'
}
function statusText(s: string) {
  return { DRAFT: '草稿', CONFIRMED: '已确认', CLOSED: '已关闭' }[s] || s
}
function statusType(s: string) {
  return ({ DRAFT: 'info', CONFIRMED: 'success', CLOSED: 'warning' } as any)[s] || 'info'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await purchaseApi.orders(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

function addLine() {
  form.lines.push({ material_id: undefined, unit: '', order_qty: '', unit_price: '' })
}
function onMaterialChange(row: any, val: string) {
  const m = materials.value.find((x) => x.id === val)
  row.unit = m?.unit || ''
}

function openCreate() {
  form.supplier_id = undefined
  form.remark = ''
  form.lines = []
  addLine()
  dialog.value = true
}

async function save() {
  if (!form.supplier_id) {
    ElMessage.warning('请选择供应商')
    return
  }
  const lines = form.lines.filter((l) => l.material_id)
  if (lines.length === 0) {
    ElMessage.warning('请至少添加一条采购明细')
    return
  }
  for (const l of lines) {
    const q = Number(l.order_qty)
    if (!Number.isFinite(q) || q <= 0) {
      ElMessage.warning('订购数量必须为正数')
      return
    }
    if (String(l.unit_price ?? '').trim() === '' || Number(l.unit_price) < 0 || Number.isNaN(Number(l.unit_price))) {
      ElMessage.warning('请填写正确的采购单价')
      return
    }
  }
  const body = {
    supplier_id: form.supplier_id,
    remark: form.remark,
    lines: lines.map((l) => ({ material_id: l.material_id, order_qty: String(l.order_qty), unit_price: String(l.unit_price) })),
  }
  saving.value = true
  try {
    const res: any = await purchaseApi.createOrder(body)
    ElMessage.success(`采购订单 ${res.order_no} 已创建`)
    dialog.value = false
    await load(1)
  } finally {
    saving.value = false
  }
}

async function confirm(row: any) {
  await ElMessageBox.confirm(`确定确认采购订单「${row.order_no}」？`, '提示', { type: 'warning' })
  await purchaseApi.confirmOrder(row.id, row.version)
  ElMessage.success('已确认')
  await load()
}

async function close(row: any) {
  await ElMessageBox.confirm(`确定关闭采购订单「${row.order_no}」？`, '提示', { type: 'warning' })
  await purchaseApi.closeOrder(row.id, row.version)
  ElMessage.success('已关闭')
  await load()
}

async function openDetail(row: any) {
  detail.value = await purchaseApi.order(row.id)
  detailDialog.value = true
}

async function loadRefs() {
  suppliers.value = await masterApi.all('suppliers')
  materials.value = await masterApi.all('materials')
}

load(1)
loadRefs()
</script>
