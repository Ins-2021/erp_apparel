<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索外协单号/加工方"
        clearable
        style="width: 240px"
        @change="onFilter"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-button @click="onFilter">查询</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_outsource')" type="primary" :icon="Plus" @click="openCreate">
        新增外协单
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="外协单号" min-width="140" />
      <el-table-column prop="factory_name" label="加工方" min-width="140" />
      <el-table-column label="生产单" min-width="140">
        <template #default="{ row }">{{ row.production_order_no || '-' }}</template>
      </el-table-column>
      <el-table-column label="工序" min-width="110">
        <template #default="{ row }">{{ row.process_name || '-' }}</template>
      </el-table-column>
      <el-table-column prop="qty" label="数量" width="90" />
      <el-table-column label="单价" width="110">
        <template #default="{ row }">
          <span class="money">￥{{ row.unit_price }}</span>
        </template>
      </el-table-column>
      <el-table-column label="金额" width="120">
        <template #default="{ row }">
          <span class="money">￥{{ amount(row) }}</span>
        </template>
      </el-table-column>
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusText(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="240" fixed="right">
        <template #default="{ row }">
          <el-button
            v-if="auth.has('manage_outsource') && row.status === 'DRAFT'"
            size="small"
            type="primary"
            @click="doSend(row)"
          >发送</el-button>
          <el-button
            v-if="auth.has('manage_outsource') && row.status === 'SENT'"
            size="small"
            type="success"
            @click="doReceive(row)"
          >收货</el-button>
          <el-button
            v-if="auth.has('manage_outsource') && row.status === 'RECEIVED'"
            size="small"
            type="warning"
            @click="doClose(row)"
          >关闭</el-button>
          <el-button
            v-if="auth.has('manage_outsource') && (row.status === 'DRAFT' || row.status === 'SENT')"
            size="small"
            type="danger"
            @click="doCancel(row)"
          >取消</el-button>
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

    <el-dialog v-model="dialog" title="新增外协单" width="560px">
      <el-form :model="form" label-width="100px">
        <el-form-item label="加工方" required>
          <el-select v-model="form.factory_id" filterable placeholder="选择外协加工方" style="width: 100%">
            <el-option v-for="f in factories" :key="f.id" :label="`${f.code || ''} ${f.name}`" :value="f.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="生产单">
          <el-select v-model="form.production_order_id" filterable clearable placeholder="可留空" style="width: 100%">
            <el-option
              v-for="o in orders"
              :key="o.id"
              :label="`${o.order_no} ${o.style_no || ''} ${o.style_name || ''}`"
              :value="o.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="工序">
          <el-select v-model="form.process_id" filterable clearable placeholder="可留空" style="width: 100%">
            <el-option v-for="p in processes" :key="p.id" :label="`${p.code || ''} ${p.name}`" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="数量" required>
          <el-input-number v-model="form.qty" :min="1" :controls="false" style="width: 100%" />
        </el-form-item>
        <el-form-item label="单价" required>
          <el-input v-model="form.unit_price" placeholder="如 2.50" />
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" type="textarea" :rows="2" />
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
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Search } from '@element-plus/icons-vue'
import { masterApi, outsourceApi, productionApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const loading = ref(false)
const saving = ref(false)

const factories = ref<any[]>([])
const orders = ref<any[]>([])
const processes = ref<any[]>([])

const dialog = ref(false)
const form = reactive<any>({
  factory_id: null,
  production_order_id: null,
  process_id: null,
  qty: 1,
  unit_price: '',
  remark: '',
})

function statusText(s: string): any {
  return (
    { DRAFT: '草稿', SENT: '已发送', RECEIVED: '已收货', CLOSED: '已关闭', CANCELLED: '已取消' } as any
  )[s] || s
}
function statusType(s: string): any {
  return (
    { DRAFT: 'info', SENT: 'warning', RECEIVED: 'success', CLOSED: 'info', CANCELLED: 'danger' } as any
  )[s] || 'info'
}
function amount(row: any) {
  const v = Number(row.qty || 0) * Number(row.unit_price || 0)
  return isNaN(v) ? '0.00' : v.toFixed(2)
}

async function reload() {
  loading.value = true
  try {
    const r = await outsourceApi.list({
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

function onFilter() {
  page.value = 1
  reload()
}
function onPage(p: number) {
  page.value = p
  reload()
}

function openCreate() {
  form.factory_id = null
  form.production_order_id = null
  form.process_id = null
  form.qty = 1
  form.unit_price = ''
  form.remark = ''
  dialog.value = true
}

async function save() {
  if (!form.factory_id) {
    ElMessage.warning('请选择加工方')
    return
  }
  if (!form.qty || form.qty <= 0) {
    ElMessage.warning('外协数量必须大于 0')
    return
  }
  if (form.unit_price === '' || form.unit_price == null) {
    ElMessage.warning('请输入单价')
    return
  }
  saving.value = true
  try {
    const body: any = {
      factory_id: form.factory_id,
      qty: form.qty,
      unit_price: String(form.unit_price),
    }
    if (form.production_order_id) body.production_order_id = form.production_order_id
    if (form.process_id) body.process_id = form.process_id
    if (form.remark) body.remark = form.remark
    await outsourceApi.create(body)
    ElMessage.success('已创建')
    dialog.value = false
    await reload()
  } finally {
    saving.value = false
  }
}

async function doSend(row: any) {
  try {
    await ElMessageBox.confirm(`确认发送外协单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await outsourceApi.send(row.id)
  ElMessage.success('已发送')
  await reload()
}

async function doReceive(row: any) {
  try {
    await ElMessageBox.confirm(`确认收货外协单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await outsourceApi.receive(row.id)
  ElMessage.success('已收货')
  await reload()
}

async function doClose(row: any) {
  try {
    await ElMessageBox.confirm(`确认关闭外协单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await outsourceApi.close(row.id)
  ElMessage.success('已关闭')
  await reload()
}

async function doCancel(row: any) {
  try {
    await ElMessageBox.confirm(`确认取消外协单 ${row.order_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await outsourceApi.cancel(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    const [f, o, p] = await Promise.all([
      masterApi.all('outsource-factories'),
      productionApi.list({ page: 1, page_size: 500, status: 'CONFIRMED' }),
      masterApi.all('processes'),
    ])
    factories.value = f
    orders.value = o.items
    processes.value = p
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
