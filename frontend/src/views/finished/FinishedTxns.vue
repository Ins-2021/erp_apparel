<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索流水号/款号/款式"
        clearable
        style="width: 260px"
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
      <el-table-column prop="txn_no" label="流水号" min-width="150" />
      <el-table-column prop="style_no" label="款号" min-width="130" />
      <el-table-column prop="style_name" label="款式" min-width="150" />
      <el-table-column prop="color_name" label="颜色" min-width="100" />
      <el-table-column prop="size_name" label="尺码" width="90" />
      <el-table-column prop="warehouse_name" label="仓库" min-width="120" />
      <el-table-column label="方向" width="90">
        <template #default="{ row }">
          <el-tag :type="row.direction === 'IN' ? 'success' : 'danger'" size="small">
            {{ row.direction === 'IN' ? '入库' : '出库' }}
          </el-tag>
        </template>
      </el-table-column>
      <el-table-column label="数量" width="100">
        <template #default="{ row }">{{ row.qty }}</template>
      </el-table-column>
      <el-table-column prop="source_type" label="来源" min-width="130" />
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
        :total="total"
        :page-size="pageSize"
        :current-page="page"
        @current-change="onPage"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Search, Refresh } from '@element-plus/icons-vue'
import { finishedApi, masterApi } from '@/api'

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const keyword = ref('')
const warehouseId = ref('')
const loading = ref(false)

const warehouses = ref<any[]>([])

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
    const r = await finishedApi.txns({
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

onMounted(async () => {
  try {
    warehouses.value = await masterApi.all('warehouses')
  } catch {
    /* ignore */
  }
  await reload()
})
</script>
