<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索换货单号/客户"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select v-model="status" placeholder="全部状态" clearable style="width: 150px" @change="reload">
        <el-option label="草稿" value="DRAFT" />
        <el-option label="已过账" value="POSTED" />
        <el-option label="已取消" value="CANCELLED" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button v-if="auth.has('manage_return')" type="primary" :icon="Plus" @click="openCreate">
        新增换货
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="exchange_no" label="换货单号" min-width="150" />
      <el-table-column label="关联退货单" min-width="150">
        <template #default="{ row }">{{ row.return_no }}</template>
      </el-table-column>
      <el-table-column prop="customer_name" label="客户" min-width="140" />
      <el-table-column prop="warehouse_name" label="仓库" min-width="120" />
      <el-table-column label="状态" width="100">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusLabel(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="创建时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.created_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="180" fixed="right">
        <template #default="{ row }">
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_return')"
            size="small"
            type="primary"
            @click="post(row)"
          >过账</el-button>
          <el-button
            v-if="row.status === 'DRAFT' && auth.has('manage_return')"
            size="small"
            type="danger"
            @click="cancel(row)"
          >取消</el-button>
          <span v-if="row.status !== 'DRAFT'" class="muted">-</span>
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

    <el-dialog v-model="dialog" title="新增换货单" width="900px" top="6vh">
      <el-form :model="form" label-width="100px">
        <el-form-item label="退货单" required>
          <el-select
            v-model="form.sales_return_id"
            filterable
            style="width: 100%"
            placeholder="选择已过账的退货单"
            @change="onReturnChange"
          >
            <el-option
              v-for="r in returns"
              :key="r.id"
              :label="`${r.return_no} ${r.customer_name || ''}`"
              :value="r.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="换货仓库" required>
          <el-select v-model="form.warehouse_id" filterable style="width: 100%" placeholder="选择仓库">
            <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="备注">
          <el-input v-model="form.remark" placeholder="可留空" />
        </el-form-item>
      </el-form>

      <div class="line-head">
        <b>换货明细</b>
        <el-button size="small" :icon="Plus" @click="addLine">添加明细</el-button>
      </div>
      <el-table :data="form.lines" border size="small">
        <el-table-column label="款式" min-width="150">
          <template #default="{ row }">
            <el-select v-model="row.style_id" filterable style="width: 100%" placeholder="款式">
              <el-option
                v-for="s in styles"
                :key="s.id"
                :label="`${s.style_no || ''} ${s.name || ''}`"
                :value="s.id"
              />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="颜色" min-width="120">
          <template #default="{ row }">
            <el-select v-model="row.color_id" filterable style="width: 100%" placeholder="颜色">
              <el-option v-for="c in colors" :key="c.id" :label="c.name" :value="c.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="尺码" min-width="110">
          <template #default="{ row }">
            <el-select v-model="row.size_id" filterable style="width: 100%" placeholder="尺码">
              <el-option v-for="z in sizes" :key="z.id" :label="z.name" :value="z.id" />
            </el-select>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="100">
          <template #default="{ row }"><el-input v-model="row.qty" placeholder="数量" /></template>
        </el-table-column>
        <el-table-column label="单价" width="110">
          <template #default="{ row }"><el-input v-model="row.unit_price" placeholder="单价" /></template>
        </el-table-column>
        <el-table-column label="操作" width="70">
          <template #default="{ $index }">
            <el-button size="small" type="danger" link @click="form.lines.splice($index, 1)">删除</el-button>
          </template>
        </el-table-column>
        <template #empty><el-empty description="请添加换货明细" /></template>
      </el-table>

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
import { Plus, Search, Refresh } from '@element-plus/icons-vue'
import { masterApi, returnsApi } from '@/api'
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
const styles = ref<any[]>([])
const colors = ref<any[]>([])
const sizes = ref<any[]>([])
const returns = ref<any[]>([])

const dialog = ref(false)
const saving = ref(false)
const form = reactive<any>({
  sales_return_id: null,
  warehouse_id: null,
  remark: '',
  lines: [] as any[],
})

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
    const r = await returnsApi.exchanges({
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
  form.lines.push({ style_id: null, color_id: null, size_id: null, qty: '', unit_price: '' })
}

function onReturnChange(id: string) {
  if (!id) return
  const r = returns.value.find((x) => x.id === id)
  if (r && r.warehouse_id) form.warehouse_id = r.warehouse_id
}

async function openCreate() {
  form.sales_return_id = null
  form.warehouse_id = null
  form.remark = ''
  form.lines = []
  addLine()
  try {
    const r = await returnsApi.list({ page: 1, page_size: 200, status: 'POSTED', kind: 'RETURN' })
    returns.value = r.items || []
  } catch {
    /* ignore */
  }
  dialog.value = true
}

async function save() {
  if (!form.sales_return_id) {
    ElMessage.warning('请选择退货单')
    return
  }
  if (!form.warehouse_id) {
    ElMessage.warning('请选择换货仓库')
    return
  }
  const lines = (form.lines || []).filter((l: any) => l.style_id)
  if (!lines.length) {
    ElMessage.warning('请至少录入一条换货明细')
    return
  }
  for (const l of lines) {
    if (!l.color_id || !l.size_id) {
      ElMessage.warning('请为每条明细选择颜色和尺码')
      return
    }
    if (Number(l.qty) <= 0) {
      ElMessage.warning('换货数量必须大于 0')
      return
    }
  }
  saving.value = true
  try {
    await returnsApi.createExchange({
      sales_return_id: form.sales_return_id,
      warehouse_id: form.warehouse_id,
      remark: form.remark || undefined,
      lines: lines.map((l: any) => ({
        style_id: l.style_id,
        color_id: l.color_id,
        size_id: l.size_id,
        qty: l.qty,
        unit_price: l.unit_price,
      })),
    })
    ElMessage.success('已创建换货单')
    dialog.value = false
    page.value = 1
    await reload()
  } finally {
    saving.value = false
  }
}

async function post(row: any) {
  try {
    await ElMessageBox.confirm(`过账换货单 ${row.exchange_no}？过账后将按明细扣减成品库存。`, '提示', {
      type: 'warning',
    })
  } catch {
    return
  }
  await returnsApi.postExchange(row.id)
  ElMessage.success('已过账')
  await reload()
}

async function cancel(row: any) {
  try {
    await ElMessageBox.confirm(`取消换货单 ${row.exchange_no}？`, '提示', { type: 'warning' })
  } catch {
    return
  }
  await returnsApi.cancelExchange(row.id)
  ElMessage.success('已取消')
  await reload()
}

onMounted(async () => {
  try {
    ;[warehouses.value, styles.value, colors.value, sizes.value] = await Promise.all([
      masterApi.all('warehouses'),
      masterApi.all('styles'),
      masterApi.all('colors'),
      masterApi.all('sizes'),
    ])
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
</style>
