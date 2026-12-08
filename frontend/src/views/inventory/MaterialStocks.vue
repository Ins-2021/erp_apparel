<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索物料编号/名称"
        clearable
        style="width: 240px"
        @change="reload"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-select
        v-model="warehouseId"
        placeholder="全部仓库"
        clearable
        filterable
        style="width: 180px"
        @change="reload"
      >
        <el-option v-for="w in warehouses" :key="w.id" :label="w.name" :value="w.id" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="material_code" label="物料编号" min-width="130" />
      <el-table-column prop="material_name" label="物料名称" min-width="160" />
      <el-table-column prop="spec" label="规格" min-width="120">
        <template #default="{ row }">{{ row.spec || '-' }}</template>
      </el-table-column>
      <el-table-column prop="warehouse_name" label="仓库" min-width="120" />
      <el-table-column label="结存数量" min-width="110">
        <template #default="{ row }">{{ row.qty }}</template>
      </el-table-column>
      <el-table-column prop="unit" label="单位" width="90">
        <template #default="{ row }">{{ row.unit || '-' }}</template>
      </el-table-column>
      <el-table-column label="操作" width="110" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="openTxns(row)">查看流水</el-button>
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

    <el-drawer v-model="drawer" title="库存变动流水" size="720px">
      <div class="muted" style="margin-bottom: 12px">
        {{ txnTitle }}
      </div>
      <el-table :data="txnRows" v-loading="txnLoading" border stripe>
        <el-table-column prop="txn_no" label="流水号" min-width="140" />
        <el-table-column label="方向" width="80">
          <template #default="{ row }">
            <el-tag :type="row.direction === 'IN' ? 'success' : 'danger'" size="small">
              {{ row.direction === 'IN' ? '入库' : '出库' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column label="数量" width="100">
          <template #default="{ row }">{{ row.qty }}</template>
        </el-table-column>
        <el-table-column prop="source_type" label="来源" min-width="140" />
        <el-table-column prop="remark" label="备注" min-width="140">
          <template #default="{ row }">{{ row.remark || '-' }}</template>
        </el-table-column>
        <el-table-column label="时间" min-width="170">
          <template #default="{ row }">{{ fmt(row.created_at) }}</template>
        </el-table-column>
        <template #empty><el-empty description="暂无流水" /></template>
      </el-table>
      <div class="pager">
        <el-pagination
          layout="total, prev, pager, next"
          :total="txnTotal"
          :page-size="txnPageSize"
          :current-page="txnPage"
          @current-change="onTxnPage"
        />
      </div>
    </el-drawer>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Search, Refresh } from '@element-plus/icons-vue'
import { inventoryApi, masterApi } from '@/api'

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const warehouseId = ref('')
const loading = ref(false)

const warehouses = ref<any[]>([])

const drawer = ref(false)
const txnLoading = ref(false)
const txnRows = ref<any[]>([])
const txnTotal = ref(0)
const txnPage = ref(1)
const txnPageSize = ref(20)
const txnFilter = ref<any>({ material_id: '', warehouse_id: '' })
const txnTitle = ref('')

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
    const r = await inventoryApi.stocks({
      page: page.value,
      page_size: pageSize.value,
      keyword: keyword.value || undefined,
      warehouse_id: warehouseId.value || undefined,
    })
    rows.value = r.items
    total.value = r.total
  } finally {
    loading.value = false
  }
}

async function openTxns(row: any) {
  txnFilter.value = { material_id: row.material_id, warehouse_id: row.warehouse_id }
  txnTitle.value = `${row.material_code} ${row.material_name} · ${row.warehouse_name}`
  txnPage.value = 1
  drawer.value = true
  await loadTxns()
}

async function loadTxns() {
  txnLoading.value = true
  try {
    const r = await inventoryApi.txns({
      page: txnPage.value,
      page_size: txnPageSize.value,
      material_id: txnFilter.value.material_id,
      warehouse_id: txnFilter.value.warehouse_id,
    })
    txnRows.value = r.items
    txnTotal.value = r.total
  } finally {
    txnLoading.value = false
  }
}

function onTxnPage(p: number) {
  txnPage.value = p
  loadTxns()
}

onMounted(async () => {
  try {
    warehouses.value = await masterApi.all('warehouses')
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
