<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">采购收货 / 冲销</h2>
    </div>

    <el-tabs v-model="tab">
      <el-tab-pane label="采购收货" name="receipt">
        <el-form label-width="100px" style="max-width: 1000px">
          <el-form-item label="采购订单" required>
            <el-select
              v-model="orderId"
              placeholder="选择已确认的采购订单"
              filterable
              style="width: 320px"
              @change="onOrderChange"
            >
              <el-option v-for="o in confirmedOrders" :key="o.id" :label="`${o.order_no} ${o.supplier_name_snapshot}`" :value="o.id" />
            </el-select>
          </el-form-item>
          <el-form-item label="收货仓库" required>
            <el-select v-model="warehouseId" placeholder="选择仓库" style="width: 320px">
              <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
            </el-select>
          </el-form-item>
          <el-form-item label="备注"><el-input v-model="remark" style="width: 480px" /></el-form-item>
          <el-form-item label="收货明细" required>
            <div style="width: 100%">
              <el-table :data="receiptLines" border size="small">
                <el-table-column prop="material_code_snapshot" label="物料编号" width="140" />
                <el-table-column prop="material_name_snapshot" label="物料名称" min-width="140" />
                <el-table-column prop="unit_snapshot" label="单位" width="80" />
                <el-table-column prop="order_qty" label="订购数量" width="110" align="right" />
                <el-table-column prop="received_qty" label="已收货" width="100" align="right" />
                <el-table-column label="本次收货" width="150">
                  <template #default="{ row }">
                    <el-input v-model="row.qty" placeholder="数量" />
                  </template>
                </el-table-column>
                <template #empty><span class="muted">请选择采购订单</span></template>
              </el-table>
            </div>
          </el-form-item>
          <el-form-item>
            <el-button type="primary" :loading="saving" @click="submitReceipt">创建收货单</el-button>
          </el-form-item>
        </el-form>

        <el-descriptions v-if="lastReceipt" :column="3" border style="max-width: 760px; margin-bottom: 12px">
          <el-descriptions-item label="收货单号">{{ lastReceipt.receipt_no }}</el-descriptions-item>
          <el-descriptions-item label="状态">
            <el-tag :type="lastReceipt.status === 'POSTED' ? 'success' : 'info'" size="small">
              {{ statusText(lastReceipt.status) }}
            </el-tag>
          </el-descriptions-item>
          <el-descriptions-item label="创建时间">{{ fmtTime(lastReceipt.created_at) }}</el-descriptions-item>
        </el-descriptions>
        <el-button v-if="lastReceipt && lastReceipt.status === 'DRAFT'" type="warning" :loading="posting" @click="doPost">
          过账收货单
        </el-button>
        <span v-else-if="lastReceipt && lastReceipt.status === 'POSTED'" class="muted">该收货单已过账。</span>
      </el-tab-pane>

      <el-tab-pane label="采购收货冲销" name="reversal">
        <el-alert
          type="info"
          :closable="false"
          show-icon
          title="冲销需指定收货单及其收货明细行 ID（后端未提供收货单查询接口，请在创建/过账后记录行 ID，或直接填写）。"
          style="margin-bottom: 12px"
        />
        <el-table :data="postedReceipts" border stripe style="max-width: 760px">
          <el-table-column prop="receipt_no" label="收货单号" min-width="160" />
          <el-table-column label="状态" width="100">
            <template #default="{ row }">
              <el-tag :type="row.status === 'POSTED' ? 'success' : 'info'" size="small">{{ statusText(row.status) }}</el-tag>
            </template>
          </el-table-column>
          <el-table-column label="创建时间" width="180">
            <template #default="{ row }">{{ fmtTime(row.created_at) }}</template>
          </el-table-column>
          <el-table-column label="操作" width="100">
            <template #default="{ row }">
              <el-button link type="primary" @click="openReversal(row.receipt_no)">冲销</el-button>
            </template>
          </el-table-column>
          <template #empty><span class="muted">本会话暂无已过账收货单，请手动冲销。</span></template>
        </el-table>
        <el-button style="margin-top: 12px" type="primary" plain @click="openReversal('')">手动冲销</el-button>
      </el-tab-pane>
    </el-tabs>

    <el-dialog v-model="reversalDialog" title="采购收货冲销" width="720px">
      <el-form label-width="110px">
        <el-form-item label="收货单号" required>
          <el-input v-model="reversalForm.receipt_no" placeholder="收货单号仅作提示，请填写收货单 ID" style="width: 300px" />
        </el-form-item>
        <el-form-item label="收货单 ID" required>
          <el-input v-model="reversalForm.receipt_id" placeholder="收货单 UUID" style="width: 400px" />
        </el-form-item>
        <el-form-item label="冲销原因" required>
          <el-input v-model="reversalForm.reason" type="textarea" style="width: 480px" />
        </el-form-item>
        <el-form-item label="冲销明细" required>
          <div style="width: 100%">
            <el-table :data="reversalForm.lines" border size="small">
              <el-table-column label="收货明细行 ID" min-width="280">
                <template #default="{ row }"><el-input v-model="row.receipt_line_id" placeholder="收货明细行 UUID" /></template>
              </el-table-column>
              <el-table-column label="冲销数量" width="150">
                <template #default="{ row }"><el-input v-model="row.qty" placeholder="数量" /></template>
              </el-table-column>
              <el-table-column label="操作" width="80">
                <template #default="{ $index }">
                  <el-button link type="danger" @click="reversalForm.lines.splice($index, 1)">删除</el-button>
                </template>
              </el-table-column>
            </el-table>
            <el-button style="margin-top: 8px" @click="reversalForm.lines.push({ receipt_line_id: '', qty: '' })">
              <el-icon><Plus /></el-icon>&nbsp;添加明细
            </el-button>
          </div>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="reversalDialog = false">取消</el-button>
        <el-button type="primary" :loading="reversing" @click="submitReversal">提交冲销</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { masterApi, purchaseApi } from '@/api'

const tab = ref('receipt')
const warehouses = ref<any[]>([])
const confirmedOrders = ref<any[]>([])

const orderId = ref<string>()
const warehouseId = ref<string>()
const remark = ref('')
const receiptLines = ref<any[]>([])
const saving = ref(false)
const posting = ref(false)
const lastReceipt = ref<any>(null)
const postedReceipts = ref<any[]>([])

const reversalDialog = ref(false)
const reversing = ref(false)
const reversalForm = reactive<any>({ receipt_no: '', receipt_id: '', reason: '', lines: [] as any[] })

function fmtTime(t?: string) {
  return t ? new Date(t).toLocaleString('zh-CN') : '-'
}
function statusText(s: string) {
  return { DRAFT: '草稿', POSTED: '已过账', REVERSED: '已冲销' }[s] || s
}

async function onOrderChange(id: string) {
  receiptLines.value = []
  if (!id) return
  const detail = await purchaseApi.order(id)
  receiptLines.value = (detail.lines || []).map((l: any) => ({ ...l, qty: '' }))
}

async function submitReceipt() {
  if (!orderId.value) {
    ElMessage.warning('请选择采购订单')
    return
  }
  if (!warehouseId.value) {
    ElMessage.warning('请选择收货仓库')
    return
  }
  const lines = receiptLines.value.filter((l) => String(l.qty ?? '').trim() !== '')
  if (lines.length === 0) {
    ElMessage.warning('请至少填写一条收货明细')
    return
  }
  for (const l of lines) {
    const q = Number(l.qty)
    if (!Number.isFinite(q) || q <= 0) {
      ElMessage.warning('收货数量必须为正数')
      return
    }
  }
  const body = {
    purchase_order_id: orderId.value,
    warehouse_id: warehouseId.value,
    remark: remark.value,
    idempotency_key: crypto.randomUUID(),
    lines: lines.map((l) => ({ purchase_order_line_id: l.id, qty: String(l.qty) })),
  }
  saving.value = true
  try {
    lastReceipt.value = await purchaseApi.createReceipt(body)
    ElMessage.success(`收货单 ${lastReceipt.value.receipt_no} 已创建`)
  } finally {
    saving.value = false
  }
}

async function doPost() {
  posting.value = true
  try {
    lastReceipt.value = await purchaseApi.postReceipt(lastReceipt.value.id)
    ElMessage.success('收货单已过账')
    postedReceipts.value.unshift({ ...lastReceipt.value })
  } finally {
    posting.value = false
  }
}

function openReversal(receiptNo: string) {
  const found = postedReceipts.value.find((r) => r.receipt_no === receiptNo)
  reversalForm.receipt_no = receiptNo
  reversalForm.receipt_id = found?.id || ''
  reversalForm.reason = ''
  reversalForm.lines = [{ receipt_line_id: '', qty: '' }]
  reversalDialog.value = true
}

async function submitReversal() {
  if (!reversalForm.receipt_id?.trim()) {
    ElMessage.warning('请填写收货单 ID')
    return
  }
  if (!reversalForm.reason?.trim()) {
    ElMessage.warning('冲销必须填写原因')
    return
  }
  const lines = reversalForm.lines.filter((l) => String(l.receipt_line_id ?? '').trim() !== '')
  if (lines.length === 0) {
    ElMessage.warning('请至少填写一条冲销明细')
    return
  }
  for (const l of lines) {
    const q = Number(l.qty)
    if (!Number.isFinite(q) || q <= 0) {
      ElMessage.warning('冲销数量必须为正数')
      return
    }
  }
  const body = {
    receipt_id: reversalForm.receipt_id.trim(),
    reason: reversalForm.reason.trim(),
    idempotency_key: crypto.randomUUID(),
    lines: lines.map((l) => ({ receipt_line_id: l.receipt_line_id.trim(), qty: String(l.qty) })),
  }
  reversing.value = true
  try {
    const res: any = await purchaseApi.createReversal(body)
    ElMessage.success(`冲销单 ${res.reversal_no} 已创建`)
    reversalDialog.value = false
  } finally {
    reversing.value = false
  }
}

async function loadRefs() {
  warehouses.value = await masterApi.all('warehouses')
  const res = await purchaseApi.orders({ page: 1, page_size: 200, status: 'CONFIRMED' })
  confirmedOrders.value = res.items
}

loadRefs()
</script>
