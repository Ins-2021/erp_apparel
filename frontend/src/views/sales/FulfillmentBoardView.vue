<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">履约看板</h2>
    </div>

    <div class="toolbar">
      <el-button @click="load(query.page)"><el-icon><Refresh /></el-icon>&nbsp;刷新</el-button>
      <span class="muted">只读视图：待交量 = 订单需求；已配量 / 已发量 / 未发量按明细统计。</span>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="订单号" width="180" />
      <el-table-column prop="customer_name_snapshot" label="客户" min-width="150" />
      <el-table-column prop="style_no_snapshot" label="款号" width="120" />
      <el-table-column prop="color_name_snapshot" label="颜色" width="110" />
      <el-table-column prop="size_name_snapshot" label="尺码" width="90" />
      <el-table-column prop="demand_qty" label="待交量" width="100" align="right" class-name="num" />
      <el-table-column prop="allocated_qty" label="已配量" width="100" align="right" class-name="num" />
      <el-table-column prop="shipped_qty" label="已发量" width="100" align="right" class-name="num" />
      <el-table-column prop="unshipped_qty" label="未发量" width="100" align="right" class-name="num" />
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
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { salesApi } from '@/api'

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20 })

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await salesApi.fulfillmentBoard(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

load(1)
</script>
