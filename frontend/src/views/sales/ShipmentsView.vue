<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">销售配货 / 发货</h2>
    </div>

    <el-tabs v-model="tab">
      <!-- 配货 -->
      <el-tab-pane label="配货" name="alloc">
        <div class="toolbar">
          <el-button v-if="auth.can('sales_write')" type="primary" @click="openAlloc"><el-icon><Plus /></el-icon>&nbsp;新建配货</el-button>
          <span class="muted">仅已确认的销售订单可配货；确认后形成软预留，取消可释放未发预留。</span>
        </div>

        <el-table :data="allocations" border stripe>
          <el-table-column prop="allocation_no" label="配货单号" width="180" />
          <el-table-column prop="sales_order_id" label="销售订单" min-width="220" show-overflow-tooltip />
          <el-table-column prop="warehouse_id" label="仓库" min-width="220" show-overflow-tooltip />
          <el-table-column label="状态" width="110">
            <template #default="{ row }">
              <el-tag :type="allocStatusType(row.status)" size="small">{{ allocStatusText(row.status) }}</el-tag>
            </template>
          </el-table-column>
          <el-table-column label="操作" width="180" fixed="right">
            <template #default="{ row }">
              <el-button v-if="row.status === 'DRAFT'" link type="success" @click="confirmAlloc(row)">确认</el-button>
              <el-button v-if="row.status !== 'CANCELLED'" link type="danger" @click="cancelAlloc(row)">取消</el-button>
            </template>
          </el-table-column>
          <template #empty><span class="muted">暂无数据（配货单仅在当前会话中展示）</span></template>
        </el-table>
      </el-tab-pane>

      <!-- 发货 -->
      <el-tab-pane label="发货" name="ship">
        <div class="toolbar">
          <el-button v-if="auth.can('sales_write')" type="primary" @click="openShip"><el-icon><Plus /></el-icon>&nbsp;新建发货</el-button>
          <span class="muted">仅已确认的配货可发货；支持替代规格发货（需填写替代原因与客户确认信息）。</span>
        </div>

        <el-table :data="shipments" border stripe>
          <el-table-column prop="shipment_no" label="发货单号" width="180" />
          <el-table-column prop="allocation_id" label="配货单" min-width="220" show-overflow-tooltip />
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
              <el-button v-if="row.status === 'DRAFT'" link type="success" @click="postShip(row)">过账</el-button>
            </template>
          </el-table-column>
          <template #empty><span class="muted">暂无数据（发货单仅在当前会话中展示）</span></template>
        </el-table>
      </el-tab-pane>
    </el-tabs>

    <!-- 新建配货 -->
    <el-dialog v-model="allocDialog" title="新建配货" width="820px" top="8vh">
      <el-form label-width="100px">
        <el-form-item label="销售订单ID" required>
          <el-input v-model="allocForm.sales_order_id" placeholder="粘贴销售订单ID" style="width: 360px" />
          <el-button style="margin-left: 8px" :loading="loadingOrder" @click="loadOrder">加载订单明细</el-button>
        </el-form-item>
        <el-form-item label="仓库" required>
          <el-select v-model="allocForm.warehouse_id" filterable placeholder="请选择仓库" style="width: 320px">
            <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
          </el-select>
        </el-form-item>
      </el-form>

      <el-table v-if="orderLines.length" :data="orderLines" border max-height="340">
        <el-table-column prop="style_no_snapshot" label="款号" width="120" />
        <el-table-column prop="color_name_snapshot" label="颜色" width="110" />
        <el-table-column prop="size_name_snapshot" label="尺码" width="90" />
        <el-table-column prop="demand_qty" label="需求" width="90" align="right" class-name="num" />
        <el-table-column prop="allocated_qty" label="已配" width="90" align="right" class-name="num" />
        <el-table-column label="剩余" width="90" align="right" class-name="num">
          <template #default="{ row }"><span class="num">{{ row.demand_qty - row.allocated_qty }}</span></template>
        </el-table-column>
        <el-table-column label="本次配货数量" width="170">
          <template #default="{ row }">
            <el-input-number v-model="row._qty" :min="0" size="small" controls-position="right" style="width: 150px" />
          </template>
        </el-table-column>
      </el-table>

      <template #footer>
        <el-button @click="allocDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveAlloc">保存配货单</el-button>
      </template>
    </el-dialog>

    <!-- 新建发货 -->
    <el-dialog v-model="shipDialog" title="新建发货" width="1100px" top="5vh">
      <el-form label-width="100px" inline>
        <el-form-item label="配货单ID" required>
          <el-select
            v-model="shipForm.allocation_id"
            filterable
            allow-create
            default-first-option
            placeholder="选择或粘贴配货单ID"
            style="width: 420px"
          >
            <el-option
              v-for="a in confirmedAllocations"
              :key="a.id"
              :label="`${a.allocation_no} · ${a.id}`"
              :value="a.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="shipForm.remark" placeholder="备注" style="width: 240px" />
        </el-form-item>
      </el-form>

      <div class="toolbar">
        <el-button @click="addShipLine"><el-icon><Plus /></el-icon>&nbsp;新增发货明细</el-button>
        <span class="muted">填实际发货规格；替代发货需开启“替代”并填写原因与客户确认。</span>
      </div>

      <el-table :data="shipForm.lines" border>
        <el-table-column label="配货明细ID" min-width="200">
          <template #default="{ row }"><el-input v-model="row.allocation_line_id" placeholder="配货明细ID" /></template>
        </el-table-column>
        <el-table-column label="实发款号" width="150">
          <template #default="{ row }">
            <el-select v-model="row.actual_style_id" filterable placeholder="款号" style="width: 140px">
              <el-option v-for="s in styles" :key="s.id" :label="s.code" :value="s.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="实发颜色" width="140">
          <template #default="{ row }">
            <el-select v-model="row.actual_color_id" filterable placeholder="颜色" style="width: 130px">
              <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="实发尺码" width="130">
          <template #default="{ row }">
            <el-select v-model="row.actual_size_id" filterable placeholder="尺码" style="width: 120px">
              <el-option v-for="s in sizes" :key="s.id" :label="s.name" :value="s.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="130">
          <template #default="{ row }">
            <el-input-number v-model="row.actual_qty" :min="0" size="small" controls-position="right" style="width: 110px" />
          </template>
        </el-table-column>
        <el-table-column label="单价" width="120">
          <template #default="{ row }"><el-input v-model="row.unit_price" placeholder="留空取原价" /></template>
        </el-table-column>
        <el-table-column label="替代" width="80" align="center">
          <template #default="{ row }"><el-switch v-model="row.is_substitution" /></template>
        </el-table-column>
        <el-table-column label="替代原因 / 客户确认" min-width="240">
          <template #default="{ row }">
            <div v-if="row.is_substitution" style="display: flex; flex-direction: column; gap: 6px">
              <el-input v-model="row.substitution_reason" size="small" placeholder="替代原因" />
              <el-input v-model="row.customer_confirmed" size="small" placeholder="客户确认信息" />
            </div>
            <span v-else class="muted">-</span>
          </template>
        </el-table-column>
        <el-table-column label="操作" width="80" fixed="right">
          <template #default="{ $index }">
            <el-button link type="danger" @click="shipForm.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><span class="muted">请新增发货明细</span></template>
      </el-table>

      <template #footer>
        <el-button @click="shipDialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="saveShip">保存发货单</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { masterApi, salesApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()

const tab = ref('alloc')
const saving = ref(false)

// ---- 配货 ----
const allocations = ref<any[]>([])
const warehouses = ref<any[]>([])
const styles = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])

const allocDialog = ref(false)
const loadingOrder = ref(false)
const allocForm = reactive<any>({ sales_order_id: '', warehouse_id: undefined })
const orderLines = ref<any[]>([])

const confirmedAllocations = computed(() => allocations.value.filter((a) => a.status === 'CONFIRMED'))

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

function allocStatusText(s: string) {
  return { DRAFT: '草稿', CONFIRMED: '已确认', CANCELLED: '已取消' }[s] || s
}
function allocStatusType(s: string) {
  return ({ DRAFT: 'info', CONFIRMED: 'success', CANCELLED: 'danger' } as any)[s] || 'info'
}

function openAlloc() {
  loadMasters()
  Object.assign(allocForm, { sales_order_id: '', warehouse_id: undefined })
  orderLines.value = []
  allocDialog.value = true
}

async function loadOrder() {
  if (!allocForm.sales_order_id) {
    ElMessage.warning('请填写销售订单ID')
    return
  }
  loadingOrder.value = true
  try {
    const res = await salesApi.order(allocForm.sales_order_id.trim())
    orderLines.value = (res.lines || []).map((l: any) => ({ ...l, _qty: 0 }))
  } finally {
    loadingOrder.value = false
  }
}

async function saveAlloc() {
  if (!allocForm.sales_order_id || !allocForm.warehouse_id) {
    ElMessage.warning('请填写销售订单ID并选择仓库')
    return
  }
  const lines = orderLines.value
    .filter((l) => (l._qty || 0) > 0)
    .map((l) => ({ sales_order_line_id: l.id, allocated_qty: l._qty }))
  if (!lines.length) {
    ElMessage.warning('请至少填写一条配货数量')
    return
  }
  saving.value = true
  try {
    const res = await salesApi.createAllocation({
      sales_order_id: allocForm.sales_order_id.trim(),
      warehouse_id: allocForm.warehouse_id,
      lines,
    })
    allocations.value.unshift(res)
    ElMessage.success('配货单已创建')
    allocDialog.value = false
  } finally {
    saving.value = false
  }
}

async function confirmAlloc(row: any) {
  await ElMessageBox.confirm(`确定确认配货单「${row.allocation_no}」？`, '提示', { type: 'warning' })
  const res = await salesApi.confirmAllocation(row.id)
  Object.assign(row, res)
  ElMessage.success('已确认')
}

async function cancelAlloc(row: any) {
  await ElMessageBox.confirm(`确定取消配货单「${row.allocation_no}」？将释放未发预留。`, '提示', { type: 'warning' })
  const res = await salesApi.cancelAllocation(row.id)
  Object.assign(row, res)
  ElMessage.success('已取消')
}

// ---- 发货 ----
const shipments = ref<any[]>([])
const shipDialog = ref(false)
const shipForm = reactive<any>({ allocation_id: '', remark: '', lines: [] as any[] })

function emptyShipLine() {
  return {
    allocation_line_id: '',
    actual_style_id: undefined,
    actual_color_id: undefined,
    actual_size_id: undefined,
    actual_qty: 0,
    unit_price: '',
    is_substitution: false,
    substitution_reason: '',
    customer_confirmed: '',
  }
}

function openShip() {
  loadMasters()
  Object.assign(shipForm, { allocation_id: '', remark: '', lines: [emptyShipLine()] })
  shipDialog.value = true
}

function addShipLine() {
  shipForm.lines.push(emptyShipLine())
}

async function saveShip() {
  if (!shipForm.allocation_id) {
    ElMessage.warning('请选择或填写配货单ID')
    return
  }
  const lines: any[] = []
  for (const l of shipForm.lines) {
    if (!l.allocation_line_id || !l.actual_style_id || !l.actual_color_id || !l.actual_size_id) {
      ElMessage.warning('请完整填写每条发货明细的配货明细ID与实际规格')
      return
    }
    const body: any = {
      allocation_line_id: l.allocation_line_id.trim(),
      actual_style_id: l.actual_style_id,
      actual_color_id: l.actual_color_id,
      actual_size_id: l.actual_size_id,
      actual_qty: l.actual_qty,
      is_substitution: !!l.is_substitution,
    }
    if (l.unit_price !== '' && l.unit_price != null) body.unit_price = String(l.unit_price)
    if (l.is_substitution) {
      body.substitution_reason = l.substitution_reason
      body.customer_confirmed = l.customer_confirmed
    }
    lines.push(body)
  }
  if (!lines.length) {
    ElMessage.warning('请至少填写一条发货明细')
    return
  }
  saving.value = true
  try {
    const res = await salesApi.createShipment({
      allocation_id: shipForm.allocation_id,
      idempotency_key: crypto.randomUUID(),
      remark: shipForm.remark,
      lines,
    })
    shipments.value.unshift(res)
    ElMessage.success('发货单已创建')
    shipDialog.value = false
  } finally {
    saving.value = false
  }
}

async function postShip(row: any) {
  await ElMessageBox.confirm(`确定过账发货单「${row.shipment_no}」？将扣减成品库存并生成应收候选。`, '提示', { type: 'warning' })
  const res = await salesApi.postShipment(row.id)
  Object.assign(row, res)
  ElMessage.success('已过账')
}

loadMasters()
</script>
