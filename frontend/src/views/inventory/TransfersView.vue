<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">库存调拨 / 盘点</h2>
    </div>

    <el-tabs v-model="tab">
      <el-tab-pane label="仓间调拨" name="transfer">
        <el-form :model="transfer" label-width="110px" style="max-width: 980px">
          <el-form-item label="调出仓库" required>
            <el-select v-model="transfer.from_warehouse_id" placeholder="选择调出仓库" style="width: 260px">
              <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
            </el-select>
          </el-form-item>
          <el-form-item label="调入仓库" required>
            <el-select v-model="transfer.to_warehouse_id" placeholder="选择调入仓库" style="width: 260px">
              <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
            </el-select>
          </el-form-item>
          <el-form-item label="备注">
            <el-input v-model="transfer.remark" style="width: 400px" />
          </el-form-item>
          <el-form-item label="调拨明细" required>
            <div style="width: 100%">
              <el-table :data="transfer.lines" border size="small">
                <el-table-column label="物料" min-width="240">
                  <template #default="{ row }">
                    <el-select v-model="row.material_id" placeholder="选择物料" filterable style="width: 100%">
                      <el-option v-for="m in materials" :key="m.id" :label="`${m.code} ${m.name}`" :value="m.id" />
                    </el-select>
                  </template>
                </el-table-column>
                <el-table-column label="数量" width="160">
                  <template #default="{ row }">
                    <el-input v-model="row.qty" placeholder="如 10" />
                  </template>
                </el-table-column>
                <el-table-column label="操作" width="90">
                  <template #default="{ $index }">
                    <el-button link type="danger" @click="transfer.lines.splice($index, 1)">删除</el-button>
                  </template>
                </el-table-column>
              </el-table>
              <el-button style="margin-top: 8px" @click="transfer.lines.push({ material_id: undefined, qty: '' })">
                <el-icon><Plus /></el-icon>&nbsp;添加明细
              </el-button>
            </div>
          </el-form-item>
          <el-form-item>
            <el-button type="primary" :loading="savingTransfer" @click="submitTransfer">创建调拨单</el-button>
          </el-form-item>
        </el-form>

        <el-alert v-if="lastTransfer" type="success" :closable="false" show-icon style="margin-bottom: 12px">
          <template #title>
            调拨单 {{ lastTransfer.transfer_no }}（{{ statusText(lastTransfer.status) }}）
          </template>
        </el-alert>
        <el-descriptions v-if="lastTransfer" :column="3" border style="max-width: 760px; margin-bottom: 12px">
          <el-descriptions-item label="单号">{{ lastTransfer.transfer_no }}</el-descriptions-item>
          <el-descriptions-item label="状态">
            <el-tag :type="lastTransfer.status === 'POSTED' ? 'success' : 'info'" size="small">
              {{ statusText(lastTransfer.status) }}
            </el-tag>
          </el-descriptions-item>
          <el-descriptions-item label="创建时间">{{ fmtTime(lastTransfer.created_at) }}</el-descriptions-item>
        </el-descriptions>
        <el-button
          v-if="lastTransfer && lastTransfer.status === 'DRAFT'"
          type="warning"
          :loading="postingTransfer"
          @click="doPostTransfer"
        >过账调拨单</el-button>
        <span v-else-if="lastTransfer && lastTransfer.status === 'POSTED'" class="muted">该调拨单已过账。</span>
      </el-tab-pane>

      <el-tab-pane label="库存盘点" name="stocktake">
        <el-form :model="stocktake" label-width="110px" style="max-width: 980px">
          <el-form-item label="盘点仓库" required>
            <el-select v-model="stocktake.warehouse_id" placeholder="选择仓库" style="width: 260px">
              <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
            </el-select>
          </el-form-item>
          <el-form-item label="盘点明细" required>
            <div style="width: 100%">
              <el-table :data="stocktake.lines" border size="small">
                <el-table-column label="物料" min-width="240">
                  <template #default="{ row }">
                    <el-select v-model="row.material_id" placeholder="选择物料" filterable style="width: 100%">
                      <el-option v-for="m in materials" :key="m.id" :label="`${m.code} ${m.name}`" :value="m.id" />
                    </el-select>
                  </template>
                </el-table-column>
                <el-table-column label="实盘数量" width="160">
                  <template #default="{ row }">
                    <el-input v-model="row.actual_qty" placeholder="实盘数" />
                  </template>
                </el-table-column>
                <el-table-column label="操作" width="90">
                  <template #default="{ $index }">
                    <el-button link type="danger" @click="stocktake.lines.splice($index, 1)">删除</el-button>
                  </template>
                </el-table-column>
              </el-table>
              <el-button style="margin-top: 8px" @click="stocktake.lines.push({ material_id: undefined, actual_qty: '' })">
                <el-icon><Plus /></el-icon>&nbsp;添加明细
              </el-button>
            </div>
          </el-form-item>
          <el-form-item>
            <el-button type="primary" :loading="savingStocktake" @click="submitStocktake">创建盘点单</el-button>
          </el-form-item>
        </el-form>

        <el-alert v-if="lastStocktake" type="success" :closable="false" show-icon style="margin-bottom: 12px">
          <template #title>
            盘点单 {{ lastStocktake.stocktake_no }}（{{ statusText(lastStocktake.status) }}）
          </template>
        </el-alert>
        <el-descriptions v-if="lastStocktake" :column="3" border style="max-width: 760px; margin-bottom: 12px">
          <el-descriptions-item label="单号">{{ lastStocktake.stocktake_no }}</el-descriptions-item>
          <el-descriptions-item label="状态">
            <el-tag :type="lastStocktake.status === 'POSTED' ? 'success' : 'info'" size="small">
              {{ statusText(lastStocktake.status) }}
            </el-tag>
          </el-descriptions-item>
          <el-descriptions-item label="创建时间">{{ fmtTime(lastStocktake.created_at) }}</el-descriptions-item>
        </el-descriptions>
        <el-button
          v-if="lastStocktake && lastStocktake.status === 'DRAFT'"
          type="warning"
          :loading="postingStocktake"
          @click="doPostStocktake"
        >过账盘点单</el-button>
        <span v-else-if="lastStocktake && lastStocktake.status === 'POSTED'" class="muted">该盘点单已过账。</span>
      </el-tab-pane>
    </el-tabs>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { inventoryApi, masterApi } from '@/api'

const tab = ref('transfer')
const warehouses = ref<any[]>([])
const materials = ref<any[]>([])

const transfer = reactive<any>({
  from_warehouse_id: undefined,
  to_warehouse_id: undefined,
  remark: '',
  lines: [{ material_id: undefined, qty: '' }],
})
const savingTransfer = ref(false)
const postingTransfer = ref(false)
const lastTransfer = ref<any>(null)

const stocktake = reactive<any>({
  warehouse_id: undefined,
  lines: [{ material_id: undefined, actual_qty: '' }],
})
const savingStocktake = ref(false)
const postingStocktake = ref(false)
const lastStocktake = ref<any>(null)

function fmtTime(t?: string) {
  return t ? new Date(t).toLocaleString('zh-CN') : '-'
}
function statusText(s: string) {
  return s === 'POSTED' ? '已过账' : s === 'DRAFT' ? '草稿' : s
}

function validateLines(lines: any[], qtyKey: string) {
  const cleaned = lines.filter((l) => l.material_id || String(l[qtyKey] ?? '').trim() !== '')
  if (cleaned.length === 0) return { ok: false, msg: '请至少填写一条明细' }
  for (const l of cleaned) {
    if (!l.material_id) return { ok: false, msg: '存在未选择物料的明细' }
    const q = Number(l[qtyKey])
    if (!Number.isFinite(q) || q <= 0) return { ok: false, msg: '数量必须为正数' }
  }
  return { ok: true, cleaned }
}

async function submitTransfer() {
  if (!transfer.from_warehouse_id || !transfer.to_warehouse_id) {
    ElMessage.warning('请选择调出与调入仓库')
    return
  }
  if (transfer.from_warehouse_id === transfer.to_warehouse_id) {
    ElMessage.warning('调出与调入仓库不能相同')
    return
  }
  const v = validateLines(transfer.lines, 'qty')
  if (!v.ok) {
    ElMessage.warning(v.msg)
    return
  }
  const body = {
    from_warehouse_id: transfer.from_warehouse_id,
    to_warehouse_id: transfer.to_warehouse_id,
    remark: transfer.remark,
    lines: v.cleaned!.map((l: any) => ({ material_id: l.material_id, qty: String(l.qty) })),
    idempotency_key: crypto.randomUUID(),
  }
  savingTransfer.value = true
  try {
    lastTransfer.value = await inventoryApi.createTransfer(body)
    ElMessage.success('调拨单已创建')
    transfer.lines = [{ material_id: undefined, qty: '' }]
    transfer.remark = ''
  } finally {
    savingTransfer.value = false
  }
}

async function doPostTransfer() {
  await ElMessageBox.confirm(`确定过账调拨单「${lastTransfer.value.transfer_no}」？`, '提示', { type: 'warning' })
  postingTransfer.value = true
  try {
    lastTransfer.value = await inventoryApi.postTransfer(lastTransfer.value.id)
    ElMessage.success('调拨单已过账')
  } finally {
    postingTransfer.value = false
  }
}

async function submitStocktake() {
  if (!stocktake.warehouse_id) {
    ElMessage.warning('请选择盘点仓库')
    return
  }
  const v = validateLines(stocktake.lines, 'actual_qty')
  if (!v.ok) {
    ElMessage.warning(v.msg)
    return
  }
  const body = {
    warehouse_id: stocktake.warehouse_id,
    lines: v.cleaned!.map((l: any) => ({ material_id: l.material_id, actual_qty: String(l.actual_qty) })),
  }
  savingStocktake.value = true
  try {
    lastStocktake.value = await inventoryApi.createStocktake(body)
    ElMessage.success('盘点单已创建')
    stocktake.lines = [{ material_id: undefined, actual_qty: '' }]
  } finally {
    savingStocktake.value = false
  }
}

async function doPostStocktake() {
  await ElMessageBox.confirm(`确定过账盘点单「${lastStocktake.value.stocktake_no}」？`, '提示', { type: 'warning' })
  postingStocktake.value = true
  try {
    lastStocktake.value = await inventoryApi.postStocktake(lastStocktake.value.id)
    ElMessage.success('盘点单已过账')
  } finally {
    postingStocktake.value = false
  }
}

async function loadRefs() {
  warehouses.value = await masterApi.all('warehouses')
  materials.value = await masterApi.all('materials')
}

loadRefs()
</script>
