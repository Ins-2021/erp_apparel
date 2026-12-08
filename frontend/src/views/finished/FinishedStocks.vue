<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索款号/款式"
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
      <el-table-column prop="style_no" label="款号" min-width="130" />
      <el-table-column prop="style_name" label="款式" min-width="160" />
      <el-table-column prop="color_name" label="颜色" min-width="110" />
      <el-table-column prop="size_name" label="尺码" width="100" />
      <el-table-column prop="warehouse_name" label="仓库" min-width="120" />
      <el-table-column label="结存数量" min-width="110">
        <template #default="{ row }">{{ row.qty }}</template>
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

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await finishedApi.stocks({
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
