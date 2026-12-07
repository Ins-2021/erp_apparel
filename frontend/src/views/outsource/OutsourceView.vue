<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">外协加工</h2>
    </div>

    <el-tabs v-model="tab">
      <el-tab-pane label="外协单" name="orders">
        <div class="toolbar">
          <el-select v-model="query.status" placeholder="状态" clearable style="width: 150px" @change="load(1)">
            <el-option label="草稿" value="DRAFT" />
            <el-option label="已发出" value="ISSUED" />
            <el-option label="已关闭" value="CLOSED" />
          </el-select>
          <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
          <el-button v-if="canWrite" type="primary" @click="openCreate">
            <el-icon><Plus /></el-icon>&nbsp;新增外协单
          </el-button>
        </div>

        <el-table :data="rows" v-loading="loading" border stripe>
          <el-table-column prop="order_no" label="外协单号" width="160" />
          <el-table-column prop="partner_name_snapshot" label="加工方" min-width="130" />
          <el-table-column prop="material_code_snapshot" label="物料编号" width="130" />
          <el-table-column prop="material_name_snapshot" label="物料名称" min-width="120" />
          <el-table-column prop="unit_snapshot" label="单位" width="80" />
          <el-table-column prop="unit_price" label="外协单价" width="110" align="right" />
          <el-table-column label="状态" width="100">
            <template #default="{ row }">
              <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
            </template>
          </el-table-column>
          <el-table-column label="创建时间" width="170">
            <template #default="{ row }">{{ fmtTime(row.created_at) }}</template>
          </el-table-column>
          <el-table-column label="操作" width="180" fixed="right">
            <template #default="{ row }">
              <el-button v-if="canWrite && row.status !== 'CLOSED'" link type="primary" @click="openIssue(row)">发出</el-button>
              <el-button v-if="canWrite && row.status === 'ISSUED'" link type="success" @click="openReceipt(row)">收货</el-button>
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
      </el-tab-pane>

      <el-tab-pane label="次品处理" name="defects">
        <div class="toolbar">
          <el-button @click="loadDefects"><el-icon><Refresh /></el-icon>&nbsp;刷新</el-button>
        </div>
        <el-table :data="defects" v-loading="defectLoading" border stripe>
          <el-table-column prop="outsource_order_id" label="外协单 ID" min-width="280" />
          <el-table-column prop="material_id" label="物料 ID" min-width="280" />
          <el-table-column prop="qty" label="次品数量" width="120" align="right" />
          <el-table-column prop="handled_qty" label="已处理" width="110" align="right" />
          <el-table-column label="状态" width="110">
            <template #default="{ row }">
              <el-tag :type="row.status === 'HANDLED' ? 'success' : 'warning'" size="small">
                {{ row.status === 'HANDLED' ? '已处理' : '待处理' }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="120">
            <template #default="{ row }">
              <el-button v-if="canWrite && row.status !== 'HANDLED'" link type="primary" @click="openHandle(row)">处理</el-button>
            </template>
          </el-table-column>
          <template #empty><span class="muted">暂无次品记录</span></template>
        </el-table>
      </el-tab-pane>
    </el-tabs>

    <el-dialog v-model="createDialog" title="新增外协单" width="520px">
      <el-form label-width="110px">
        <el-form-item label="关联生产单">
          <el-select v-model="createForm.production_order_id" placeholder="可选" clearable filterable style="width: 300px">
            <el-option v-for="p in productionOrders" :key="p.id" :label="`${p.order_no} ${p.style_no_snapshot}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="外协加工方">
          <el-select v-model="createForm.partner_id" placeholder="可选" clearable filterable style="width: 300px">
            <el-option v-for="p in partners" :key="p.id" :label="`${p.code} ${p.name}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="物料" required>
          <el-select v-model="createForm.material_id" placeholder="选择物料" filterable style="width: 300px">
            <el-option v-for="m in materials" :key="m.id" :label="`${m.code} ${m.name}`" :value="m.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="外协单价" required>
          <el-input v-model="createForm.unit_price" placeholder="最多4位小数" style="width: 300px" />
        </el-form-item>
        <el-form-item label="备注"><el-input v-model="createForm.remark" style="width: 300px" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="createDialog = false">取消</el-button>
        <el-button type="primary" :loading="creating" @click="submitCreate">创建</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="issueDialog" title="外协发出" width="480px">
      <el-form label-width="100px">
        <el-form-item label="外协单">{{ current?.order_no }}</el-form-item>
        <el-form-item label="发出仓库" required>
          <el-select v-model="issueForm.warehouse_id" placeholder="选择仓库" style="width: 300px">
            <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="发出数量" required>
          <el-input v-model="issueForm.qty" placeholder="数量" style="width: 300px" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="issueDialog = false">取消</el-button>
        <el-button type="primary" :loading="issuing" @click="submitIssue">发出</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="receiptDialog" title="外协收货" width="480px">
      <el-form label-width="100px">
        <el-form-item label="外协单">{{ current?.order_no }}</el-form-item>
        <el-form-item label="收货仓库" required>
          <el-select v-model="receiptForm.warehouse_id" placeholder="选择仓库" style="width: 300px">
            <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="合格数量"><el-input v-model="receiptForm.ok_qty" placeholder="0" style="width: 300px" /></el-form-item>
        <el-form-item label="次品数量"><el-input v-model="receiptForm.defect_qty" placeholder="0" style="width: 300px" /></el-form-item>
        <el-form-item label="短少数量"><el-input v-model="receiptForm.shortage_qty" placeholder="0" style="width: 300px" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="receiptDialog = false">取消</el-button>
        <el-button type="primary" :loading="receiving" @click="submitReceipt">收货</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="handleDialog" title="次品处理" width="480px">
      <el-form label-width="100px">
        <el-form-item label="次品数量">{{ handleForm.qty_max }}</el-form-item>
        <el-form-item label="处理方式" required>
          <el-select v-model="handleForm.handling_type" style="width: 300px">
            <el-option label="退回外协返工" value="RETURN_OUTSOURCE" />
            <el-option label="转厂内返工" value="INHOUSE_REWORK" />
          </el-select>
        </el-form-item>
        <el-form-item label="处理数量" required>
          <el-input v-model="handleForm.qty" placeholder="数量" style="width: 300px" />
        </el-form-item>
        <el-form-item label="处理说明"><el-input v-model="handleForm.result" type="textarea" style="width: 300px" /></el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="handleDialog = false">取消</el-button>
        <el-button type="primary" :loading="handling" @click="submitHandle">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { masterApi, outsourceApi, productionApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const canWrite = computed(() => auth.can('outsource_write'))

const tab = ref('orders')
const warehouses = ref<any[]>([])
const materials = ref<any[]>([])
const partners = ref<any[]>([])
const productionOrders = ref<any[]>([])

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, status: undefined as string | undefined })

const defects = ref<any[]>([])
const defectLoading = ref(false)

const createDialog = ref(false)
const creating = ref(false)
const createForm = reactive<any>({ production_order_id: undefined, partner_id: undefined, material_id: undefined, unit_price: '', remark: '' })

const current = ref<any>(null)

const issueDialog = ref(false)
const issuing = ref(false)
const issueForm = reactive<any>({ warehouse_id: undefined, qty: '' })

const receiptDialog = ref(false)
const receiving = ref(false)
const receiptForm = reactive<any>({ warehouse_id: undefined, ok_qty: '', defect_qty: '', shortage_qty: '' })

const handleDialog = ref(false)
const handling = ref(false)
const handleTarget = ref<any>(null)
const handleForm = reactive<any>({ handling_type: 'RETURN_OUTSOURCE', qty: '', result: '', qty_max: '' })

function fmtTime(t?: string) {
  return t ? new Date(t).toLocaleString('zh-CN') : '-'
}
function statusText(s: string) {
  return { DRAFT: '草稿', ISSUED: '已发出', CLOSED: '已关闭' }[s] || s
}
function statusType(s: string) {
  return ({ DRAFT: 'info', ISSUED: 'success', CLOSED: 'warning' } as any)[s] || 'info'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await outsourceApi.list(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadDefects() {
  defectLoading.value = true
  try {
    defects.value = await outsourceApi.defects()
  } finally {
    defectLoading.value = false
  }
}

function openCreate() {
  createForm.production_order_id = undefined
  createForm.partner_id = undefined
  createForm.material_id = undefined
  createForm.unit_price = ''
  createForm.remark = ''
  createDialog.value = true
}

async function submitCreate() {
  if (!createForm.material_id) {
    ElMessage.warning('请选择物料')
    return
  }
  if (String(createForm.unit_price ?? '').trim() === '' || Number.isNaN(Number(createForm.unit_price)) || Number(createForm.unit_price) < 0) {
    ElMessage.warning('请填写正确的外协单价')
    return
  }
  const body = {
    production_order_id: createForm.production_order_id ?? null,
    partner_id: createForm.partner_id ?? null,
    material_id: createForm.material_id,
    unit_price: String(createForm.unit_price),
    remark: createForm.remark,
  }
  creating.value = true
  try {
    await outsourceApi.create(body)
    ElMessage.success('外协单已创建')
    createDialog.value = false
    await load(1)
  } finally {
    creating.value = false
  }
}

function openIssue(row: any) {
  current.value = row
  issueForm.warehouse_id = undefined
  issueForm.qty = ''
  issueDialog.value = true
}

async function submitIssue() {
  if (!issueForm.warehouse_id) {
    ElMessage.warning('请选择发出仓库')
    return
  }
  const q = Number(issueForm.qty)
  if (!Number.isFinite(q) || q <= 0) {
    ElMessage.warning('发出数量必须为正数')
    return
  }
  const body = {
    outsource_order_id: current.value.id,
    warehouse_id: issueForm.warehouse_id,
    qty: String(issueForm.qty),
    idempotency_key: crypto.randomUUID(),
  }
  issuing.value = true
  try {
    const res: any = await outsourceApi.issue(body)
    ElMessage.success(`发出单 ${res.issue_no} 已过账`)
    issueDialog.value = false
    await load()
  } finally {
    issuing.value = false
  }
}

function openReceipt(row: any) {
  current.value = row
  receiptForm.warehouse_id = undefined
  receiptForm.ok_qty = ''
  receiptForm.defect_qty = ''
  receiptForm.shortage_qty = ''
  receiptDialog.value = true
}

async function submitReceipt() {
  if (!receiptForm.warehouse_id) {
    ElMessage.warning('请选择收货仓库')
    return
  }
  const ok = Number(receiptForm.ok_qty || 0)
  const defect = Number(receiptForm.defect_qty || 0)
  const shortage = Number(receiptForm.shortage_qty || 0)
  if ([ok, defect, shortage].some((n) => !Number.isFinite(n) || n < 0)) {
    ElMessage.warning('收货数量不能为负')
    return
  }
  if (ok + defect + shortage <= 0) {
    ElMessage.warning('收货数量不能全为零')
    return
  }
  const body = {
    outsource_order_id: current.value.id,
    warehouse_id: receiptForm.warehouse_id,
    ok_qty: String(ok),
    defect_qty: String(defect),
    shortage_qty: String(shortage),
    idempotency_key: crypto.randomUUID(),
  }
  receiving.value = true
  try {
    const res: any = await outsourceApi.receipt(body)
    ElMessage.success(`收货单 ${res.receipt_no} 已过账`)
    receiptDialog.value = false
    await load()
    if (defect > 0 && tab.value === 'defects') await loadDefects()
  } finally {
    receiving.value = false
  }
}

function openHandle(row: any) {
  handleTarget.value = row
  handleForm.handling_type = 'RETURN_OUTSOURCE'
  handleForm.qty = ''
  handleForm.result = ''
  handleForm.qty_max = `${row.qty}（已处理 ${row.handled_qty}）`
  handleDialog.value = true
}

async function submitHandle() {
  const q = Number(handleForm.qty)
  if (!Number.isFinite(q) || q <= 0) {
    ElMessage.warning('处理数量必须为正数')
    return
  }
  const body = { handling_type: handleForm.handling_type, qty: String(handleForm.qty), result: handleForm.result }
  handling.value = true
  try {
    await outsourceApi.handleDefect(handleTarget.value.id, body)
    ElMessage.success('次品已处理')
    handleDialog.value = false
    await loadDefects()
  } finally {
    handling.value = false
  }
}

async function loadRefs() {
  warehouses.value = await masterApi.all('warehouses')
  materials.value = await masterApi.all('materials')
  partners.value = await masterApi.all('outsource_partners')
  const res = await productionApi.list({ page: 1, page_size: 200 })
  productionOrders.value = res.items
}

load(1)
loadRefs()
</script>
