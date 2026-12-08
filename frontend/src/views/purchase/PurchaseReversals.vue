<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索冲销单号/收货单号"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_purchase')" type="primary" :icon="Plus" @click="openCreate">
        新增冲销
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="reversal_no" label="冲销单号" min-width="150" />
      <el-table-column prop="receipt_no" label="关联收货单" min-width="150" />
      <el-table-column label="物料" min-width="200">
        <template #default="{ row }">{{ row.material_code }} {{ row.material_name }}</template>
      </el-table-column>
      <el-table-column label="冲销数量" width="120">
        <template #default="{ row }">{{ row.qty }}</template>
      </el-table-column>
      <el-table-column label="原因" min-width="180">
        <template #default="{ row }">{{ row.reason || '-' }}</template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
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

    <el-dialog v-model="dialog" title="新增采购冲销" width="620px" top="6vh">
      <el-form :model="form" label-width="100px">
        <el-form-item label="收货单" required>
          <el-select
            v-model="form.receipt_id"
            filterable
            style="width: 100%"
            placeholder="选择收货单"
            @change="onReceiptChange"
          >
            <el-option
              v-for="r in receipts"
              :key="r.id"
              :label="`${r.receipt_no}（${r.order_no}）`"
              :value="r.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="收货明细" required>
          <el-select
            v-model="form.receipt_line_id"
            filterable
            style="width: 100%"
            placeholder="选择收货明细行"
            :disabled="!form.receipt_id"
            @change="onLineChange"
          >
            <el-option
              v-for="l in receiptLines"
              :key="l.id"
              :label="`${l.material_code || ''} ${l.material_name || ''}（收货 ${l.qty}）`"
              :value="l.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="冲销数量" required>
          <el-input v-model="form.qty" placeholder="数量" />
        </el-form-item>
        <el-form-item label="原因">
          <el-input v-model="form.reason" type="textarea" :rows="2" placeholder="可留空" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="dialog = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">提交</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus, Search, Refresh } from '@element-plus/icons-vue'
import { purchaseApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const loading = ref(false)

const receipts = ref<any[]>([])
const receiptLines = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  receipt_id: null,
  receipt_line_id: null,
  qty: '',
  reason: '',
})

function fmt(v: any) {
  if (!v) return '-'
  return new Date(v).toLocaleString('zh-CN', { hour12: false })
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await purchaseApi.reversals({
      page: page.value,
      page_size: pageSize.value,
      keyword: keyword.value || undefined,
    })
    rows.value = r.items
    total.value = r.total
  } finally {
    loading.value = false
  }
}

async function openCreate() {
  form.receipt_id = null
  form.receipt_line_id = null
  form.qty = ''
  form.reason = ''
  receiptLines.value = []
  try {
    const r = await purchaseApi.receipts({ page: 1, page_size: 200 })
    receipts.value = (r.items || []).filter((x: any) => x.status === 'POSTED')
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function onReceiptChange(id: string) {
  form.receipt_line_id = null
  form.qty = ''
  receiptLines.value = []
  if (!id) return
  try {
    const d = await purchaseApi.getReceipt(id)
    receiptLines.value = d.lines || []
    if (receiptLines.value.length) {
      form.receipt_line_id = receiptLines.value[0].id
      form.qty = String(receiptLines.value[0].qty || '')
    }
  } catch {
    /* ignore */
  }
}

function onLineChange(id: string) {
  const l = receiptLines.value.find((x) => x.id === id)
  if (l) form.qty = String(l.qty || '')
}

async function save() {
  if (!form.receipt_line_id) {
    ElMessage.warning('请选择收货明细行')
    return
  }
  if (Number(form.qty) <= 0) {
    ElMessage.warning('冲销数量必须大于 0')
    return
  }
  saving.value = true
  try {
    await purchaseApi.createReversal({
      receipt_line_id: form.receipt_line_id,
      qty: form.qty,
      reason: form.reason || undefined,
    })
    ElMessage.success('已创建冲销单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

onMounted(reload)
</script>
