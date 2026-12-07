<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">销售退货 / 换货</h2>
    </div>

    <el-tabs v-model="tab">
      <!-- 退货单 -->
      <el-tab-pane label="退货单" name="returns">
        <div class="toolbar">
          <el-button v-if="auth.can('returns_write')" type="primary" @click="openCreate"><el-icon><Plus /></el-icon>&nbsp;新建退货</el-button>
          <el-select v-model="query.status" placeholder="状态" clearable style="width: 140px" @change="load(1)">
            <el-option label="草稿" value="DRAFT" />
            <el-option label="已收货/待验收" value="RECEIVED" />
            <el-option label="已验收" value="ACCEPTED" />
          </el-select>
          <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
        </div>

        <el-table :data="rows" v-loading="loading" border stripe>
          <el-table-column prop="return_no" label="退货单号" width="180" />
          <el-table-column prop="shipment_id" label="原发货单" min-width="220" show-overflow-tooltip />
          <el-table-column prop="customer_id" label="客户" min-width="220" show-overflow-tooltip />
          <el-table-column prop="reason" label="退货原因" min-width="140" show-overflow-tooltip />
          <el-table-column label="状态" width="130">
            <template #default="{ row }">
              <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="240" fixed="right">
            <template #default="{ row }">
              <el-button v-if="row.status === 'DRAFT'" link type="primary" @click="openReceive(row)">收货</el-button>
              <el-button v-if="row.status === 'RECEIVED'" link type="success" @click="openAccept(row)">验收分流</el-button>
              <el-button v-if="row.status === 'ACCEPTED'" link type="warning" @click="openExchange(row)">换货</el-button>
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

      <!-- 换货单 -->
      <el-tab-pane label="换货单" name="exchanges">
        <div class="toolbar">
          <span class="muted">换货单需在退货单「已验收」后从退货单列表发起；此处展示本会话创建的换货单。</span>
        </div>
        <el-table :data="exchanges" border stripe>
          <el-table-column prop="exchange_no" label="换货单号" width="180" />
          <el-table-column prop="return_id" label="退货单" min-width="220" show-overflow-tooltip />
          <el-table-column prop="warehouse_id" label="仓库" min-width="220" show-overflow-tooltip />
          <el-table-column label="状态" width="110">
            <template #default="{ row }">
              <el-tag :type="row.status === 'POSTED' ? 'success' : 'info'" size="small">
                {{ row.status === 'POSTED' ? '已过账' : '草稿' }}
              </el-tag>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="140" fixed="right">
            <template #default="{ row }">
              <el-button v-if="row.status === 'DRAFT'" link type="success" @click="postExchange(row)">过账</el-button>
            </template>
          </el-table-column>
          <template #empty><span class="muted">暂无换货单</span></template>
        </el-table>
      </el-tab-pane>
    </el-tabs>

    <!-- 新建退货 -->
    <el-dialog v-model="createDialog" title="新建退货单" width="1000px" top="6vh">
      <el-form label-width="100px" inline>
        <el-form-item label="原发货单ID" required>
          <el-input v-model="createForm.shipment_id" placeholder="粘贴已过账的发货单ID" style="width: 380px" />
        </el-form-item>
        <el-form-item label="收货仓库">
          <el-select v-model="createForm.warehouse_id" filterable clearable placeholder="可选（收货时也可指定）" style="width: 280px">
            <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="原因">
          <el-input v-model="createForm.reason" placeholder="退货原因" style="width: 240px" />
        </el-form-item>
      </el-form>

      <div class="toolbar">
        <el-button @click="addReturnLine"><el-icon><Plus /></el-icon>&nbsp;新增退货明细</el-button>
        <span class="muted">需填写原发货明细ID与退回规格；累计退货不得超过该发货明细实发数量。</span>
      </div>

      <el-table :data="createForm.lines" border>
        <el-table-column label="发货明细ID" min-width="220">
          <template #default="{ row }"><el-input v-model="row.shipment_line_id" placeholder="发货明细ID" /></template>
        </el-table-column>
        <el-table-column label="退回款号" width="160">
          <template #default="{ row }">
            <el-select v-model="row.returned_style_id" filterable placeholder="款号" style="width: 150px">
              <el-option v-for="s in styles" :key="s.id" :label="s.code" :value="s.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="退回颜色" width="150">
          <template #default="{ row }">
            <el-select v-model="row.returned_color_id" filterable placeholder="颜色" style="width: 140px">
              <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="退回尺码" width="140">
          <template #default="{ row }">
            <el-select v-model="row.returned_size_id" filterable placeholder="尺码" style="width: 130px">
              <el-option v-for="s in sizes" :key="s.id" :label="s.name" :value="s.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="130">
          <template #default="{ row }">
            <el-input-number v-model="row.qty" :min="0" size="small" controls-position="right" style="width: 110px" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="80" fixed="right">
          <template #default="{ $index }">
            <el-button link type="danger" @click="createForm.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><span class="muted">请新增退货明细</span></template>
      </el-table>

      <template #footer>
        <el-button @click="createDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveCreate">保存退货单</el-button>
      </template>
    </el-dialog>

    <!-- 收货 -->
    <el-dialog v-model="receiveDialog" title="退货收货" width="440px">
      <el-form label-width="100px">
        <el-form-item label="退货单">{{ current?.return_no }}</el-form-item>
        <el-form-item label="收货仓库" required>
          <el-select v-model="receiveWarehouseId" filterable placeholder="请选择仓库" style="width: 260px">
            <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
          </el-select>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="receiveDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveReceive">确认收货</el-button>
      </template>
    </el-dialog>

    <!-- 验收分流 -->
    <el-dialog v-model="acceptDialog" title="退货验收分流" width="820px" top="8vh">
      <div class="toolbar">
        <el-button @click="addAcceptLine"><el-icon><Plus /></el-icon>&nbsp;新增验收明细</el-button>
        <span class="muted">每条明细：可用 + 次品 + 报废 必须等于该退货明细的验收数量。</span>
      </div>
      <el-table :data="acceptForm.lines" border>
        <el-table-column label="退货明细ID" min-width="220">
          <template #default="{ row }"><el-input v-model="row.return_line_id" placeholder="退货明细ID" /></template>
        </el-table-column>
        <el-table-column label="可用" width="130">
          <template #default="{ row }">
            <el-input-number v-model="row.qty_available" :min="0" size="small" controls-position="right" style="width: 110px" />
          </template>
        </el-table-column>
        <el-table-column label="次品" width="130">
          <template #default="{ row }">
            <el-input-number v-model="row.qty_defect" :min="0" size="small" controls-position="right" style="width: 110px" />
          </template>
        </el-table-column>
        <el-table-column label="报废" width="130">
          <template #default="{ row }">
            <el-input-number v-model="row.qty_scrap" :min="0" size="small" controls-position="right" style="width: 110px" />
          </template>
        </el-table-column>
        <el-table-column label="操作" width="80" fixed="right">
          <template #default="{ $index }">
            <el-button link type="danger" @click="acceptForm.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><span class="muted">请新增验收明细</span></template>
      </el-table>
      <template #footer>
        <el-button @click="acceptDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveAccept">提交验收</el-button>
      </template>
    </el-dialog>

    <!-- 换货 -->
    <el-dialog v-model="exchangeDialog" title="换货" width="1050px" top="5vh">
      <el-form label-width="100px" inline>
        <el-form-item label="退货单">{{ current?.return_no }}</el-form-item>
        <el-form-item label="仓库" required>
          <el-select v-model="exchangeForm.warehouse_id" filterable placeholder="请选择仓库" style="width: 260px">
            <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
          </el-select>
        </el-form-item>
      </el-form>

      <div class="toolbar">
        <el-button @click="addExchangeLine"><el-icon><Plus /></el-icon>&nbsp;新增换货明细</el-button>
        <span class="muted">换出数量不得超过已验收可换数量；必须填写客户确认信息。</span>
      </div>

      <el-table :data="exchangeForm.lines" border>
        <el-table-column label="退货明细ID" min-width="200">
          <template #default="{ row }"><el-input v-model="row.return_line_id" placeholder="退货明细ID" /></template>
        </el-table-column>
        <el-table-column label="换出款号" width="140">
          <template #default="{ row }">
            <el-select v-model="row.exchange_style_id" filterable placeholder="款号" style="width: 130px">
              <el-option v-for="s in styles" :key="s.id" :label="s.code" :value="s.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="换出颜色" width="130">
          <template #default="{ row }">
            <el-select v-model="row.exchange_color_id" filterable placeholder="颜色" style="width: 120px">
              <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="换出尺码" width="120">
          <template #default="{ row }">
            <el-select v-model="row.exchange_size_id" filterable placeholder="尺码" style="width: 110px">
              <el-option v-for="s in sizes" :key="s.id" :label="s.name" :value="s.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="120">
          <template #default="{ row }">
            <el-input-number v-model="row.qty" :min="0" size="small" controls-position="right" style="width: 100px" />
          </template>
        </el-table-column>
        <el-table-column label="单价" width="110">
          <template #default="{ row }"><el-input v-model="row.unit_price" placeholder="0.00" /></template>
        </el-table-column>
        <el-table-column label="价差" width="110">
          <template #default="{ row }"><el-input v-model="row.price_diff" placeholder="0.00" /></template>
        </el-table-column>
        <el-table-column label="客户确认" min-width="160">
          <template #default="{ row }"><el-input v-model="row.customer_confirmed" placeholder="客户确认信息" /></template>
        </el-table-column>
        <el-table-column label="操作" width="80" fixed="right">
          <template #default="{ $index }">
            <el-button link type="danger" @click="exchangeForm.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><span class="muted">请新增换货明细</span></template>
      </el-table>

      <template #footer>
        <el-button @click="exchangeDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveExchange">保存换货单</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { masterApi, returnsApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()

const tab = ref('returns')
const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, status: undefined as string | undefined })
const saving = ref(false)
const current = ref<any>(null)

const warehouses = ref<any[]>([])
const styles = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])

function statusText(s: string) {
  return { DRAFT: '草稿', RECEIVED: '已收货/待验收', ACCEPTED: '已验收' }[s] || s
}
function statusType(s: string) {
  return ({ DRAFT: 'info', RECEIVED: 'warning', ACCEPTED: 'success' } as any)[s] || 'info'
}

async function loadMasters() {
  if (warehouses.value.length) return
  const [w, st, co, sz] = await Promise.all([
    masterApi.all('warehouses'),
    masterApi.all('styles'),
    masterApi.all('colors'),
    masterApi.all('sizes'),
  ])
  warehouses.value = w
  styles.value = st
  colors.value = co
  sizes.value = sz
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await returnsApi.list(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

// ---- 新建退货 ----
const createDialog = ref(false)
const createForm = reactive<any>({ shipment_id: '', warehouse_id: undefined, reason: '', lines: [] as any[] })

function emptyReturnLine() {
  return { shipment_line_id: '', returned_style_id: undefined, returned_color_id: undefined, returned_size_id: undefined, qty: 0 }
}

function openCreate() {
  loadMasters()
  Object.assign(createForm, { shipment_id: '', warehouse_id: undefined, reason: '', lines: [emptyReturnLine()] })
  createDialog.value = true
}
function addReturnLine() {
  createForm.lines.push(emptyReturnLine())
}

async function saveCreate() {
  if (!createForm.shipment_id) {
    ElMessage.warning('请填写原发货单ID')
    return
  }
  const lines: any[] = []
  for (const l of createForm.lines) {
    if (!l.shipment_line_id || !l.returned_style_id || !l.returned_color_id || !l.returned_size_id) {
      ElMessage.warning('请完整填写每条退货明细')
      return
    }
    lines.push({
      shipment_line_id: l.shipment_line_id.trim(),
      returned_style_id: l.returned_style_id,
      returned_color_id: l.returned_color_id,
      returned_size_id: l.returned_size_id,
      qty: l.qty,
    })
  }
  if (!lines.length) {
    ElMessage.warning('请至少填写一条退货明细')
    return
  }
  saving.value = true
  try {
    await returnsApi.create({
      shipment_id: createForm.shipment_id.trim(),
      warehouse_id: createForm.warehouse_id || undefined,
      reason: createForm.reason,
      idempotency_key: crypto.randomUUID(),
      lines,
    })
    ElMessage.success('退货单已创建')
    createDialog.value = false
    await load(1)
  } finally {
    saving.value = false
  }
}

// ---- 收货 ----
const receiveDialog = ref(false)
const receiveWarehouseId = ref<any>(undefined)

function openReceive(row: any) {
  loadMasters()
  current.value = row
  receiveWarehouseId.value = row.warehouse_id || undefined
  receiveDialog.value = true
}

async function saveReceive() {
  if (!receiveWarehouseId.value) {
    ElMessage.warning('请选择收货仓库')
    return
  }
  saving.value = true
  try {
    const res = await returnsApi.receive(current.value.id, receiveWarehouseId.value)
    Object.assign(current.value, res)
    ElMessage.success('已收货，进入待验收')
    receiveDialog.value = false
  } finally {
    saving.value = false
  }
}

// ---- 验收分流 ----
const acceptDialog = ref(false)
const acceptForm = reactive<any>({ lines: [] as any[] })

function emptyAcceptLine() {
  return { return_line_id: '', qty_available: 0, qty_defect: 0, qty_scrap: 0 }
}

function openAccept(row: any) {
  current.value = row
  acceptForm.lines = [emptyAcceptLine()]
  acceptDialog.value = true
}
function addAcceptLine() {
  acceptForm.lines.push(emptyAcceptLine())
}

async function saveAccept() {
  const lines: any[] = []
  for (const l of acceptForm.lines) {
    if (!l.return_line_id) {
      ElMessage.warning('请填写退货明细ID')
      return
    }
    if ((l.qty_available || 0) + (l.qty_defect || 0) + (l.qty_scrap || 0) <= 0) {
      ElMessage.warning('每条验收明细的分流数量必须大于零')
      return
    }
    lines.push({
      return_line_id: l.return_line_id.trim(),
      qty_available: l.qty_available || 0,
      qty_defect: l.qty_defect || 0,
      qty_scrap: l.qty_scrap || 0,
    })
  }
  if (!lines.length) {
    ElMessage.warning('请至少填写一条验收明细')
    return
  }
  saving.value = true
  try {
    await returnsApi.accept(current.value.id, { idempotency_key: crypto.randomUUID(), lines })
    ElMessage.success('已验收')
    acceptDialog.value = false
    await load()
  } finally {
    saving.value = false
  }
}

// ---- 换货 ----
const exchanges = ref<any[]>([])
const exchangeDialog = ref(false)
const exchangeForm = reactive<any>({ warehouse_id: undefined, lines: [] as any[] })

function emptyExchangeLine() {
  return {
    return_line_id: '',
    exchange_style_id: undefined,
    exchange_color_id: undefined,
    exchange_size_id: undefined,
    qty: 0,
    unit_price: '',
    price_diff: '',
    customer_confirmed: '',
  }
}

function openExchange(row: any) {
  loadMasters()
  current.value = row
  exchangeForm.warehouse_id = row.warehouse_id || undefined
  exchangeForm.lines = [emptyExchangeLine()]
  exchangeDialog.value = true
}
function addExchangeLine() {
  exchangeForm.lines.push(emptyExchangeLine())
}

async function saveExchange() {
  if (!exchangeForm.warehouse_id) {
    ElMessage.warning('请选择仓库')
    return
  }
  const lines: any[] = []
  for (const l of exchangeForm.lines) {
    if (!l.return_line_id || !l.exchange_style_id || !l.exchange_color_id || !l.exchange_size_id) {
      ElMessage.warning('请完整填写每条换货明细')
      return
    }
    if (!l.customer_confirmed) {
      ElMessage.warning('换货必须记录客户确认信息')
      return
    }
    lines.push({
      return_line_id: l.return_line_id.trim(),
      exchange_style_id: l.exchange_style_id,
      exchange_color_id: l.exchange_color_id,
      exchange_size_id: l.exchange_size_id,
      qty: l.qty,
      unit_price: (l.unit_price || '0').toString(),
      price_diff: (l.price_diff || '0').toString(),
      customer_confirmed: l.customer_confirmed,
    })
  }
  if (!lines.length) {
    ElMessage.warning('请至少填写一条换货明细')
    return
  }
  saving.value = true
  try {
    const res = await returnsApi.createExchange({
      return_id: current.value.id,
      warehouse_id: exchangeForm.warehouse_id,
      idempotency_key: crypto.randomUUID(),
      lines,
    })
    exchanges.value.unshift(res)
    ElMessage.success('换货单已创建')
    exchangeDialog.value = false
    tab.value = 'exchanges'
  } finally {
    saving.value = false
  }
}

async function postExchange(row: any) {
  const res = await returnsApi.postExchange(row.id)
  Object.assign(row, res)
  ElMessage.success('换货单已过账')
}

loadMasters()
load(1)
</script>
