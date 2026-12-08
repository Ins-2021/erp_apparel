<template>
  <div class="page-card">
    <div class="toolbar">
      <el-input
        v-model="keyword"
        placeholder="搜索销售单号/客户/款式"
        clearable
        style="width: 260px"
        @input="applyFilter"
        @change="applyFilter"
      >
        <template #prefix><el-icon><Search /></el-icon></template>
      </el-input>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <span class="muted">共 {{ filtered.length }} 条待履约明细</span>
    </div>

    <el-table :data="paged" v-loading="loading" border stripe>
      <el-table-column prop="order_no" label="销售单号" min-width="150" />
      <el-table-column prop="customer_name" label="客户" min-width="140" />
      <el-table-column prop="style_name" label="款式" min-width="140" />
      <el-table-column prop="color_name" label="颜色" width="110" />
      <el-table-column prop="size_name" label="尺码" width="90" />
      <el-table-column prop="demand_qty" label="需求数量" width="100" />
      <el-table-column prop="allocated_qty" label="已配货" width="100" />
      <el-table-column prop="shipped_qty" label="已发货" width="100" />
      <el-table-column label="待发货" width="110">
        <template #default="{ row }">
          <el-tag v-if="Number(row.remaining_qty) > 0" type="warning" size="small">
            {{ row.remaining_qty }}
          </el-tag>
          <el-tag v-else type="success" size="small">已完成</el-tag>
        </template>
      </el-table-column>
      <template #empty><el-empty description="暂无待履约数据" /></template>
    </el-table>

    <div class="pager">
      <el-pagination
        layout="total, prev, pager, next"
        :total="filtered.length"
        :page-size="pageSize"
        :current-page="page"
        @current-change="onPage"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Search, Refresh } from '@element-plus/icons-vue'
import { salesApi } from '@/api'

const all = ref<any[]>([])
const loading = ref(false)
const keyword = ref('')
const page = ref(1)
const pageSize = ref(20)

const filtered = computed(() => {
  const kw = keyword.value.trim().toLowerCase()
  if (!kw) return all.value
  return all.value.filter((r) =>
    [r.order_no, r.customer_name, r.style_name, r.color_name, r.size_name]
      .filter(Boolean)
      .some((v: string) => String(v).toLowerCase().includes(kw))
  )
})

const paged = computed(() => {
  const start = (page.value - 1) * pageSize.value
  return filtered.value.slice(start, start + pageSize.value)
})

function applyFilter() {
  page.value = 1
}

function onPage(p: number) {
  page.value = p
}

async function reload() {
  loading.value = true
  try {
    const r: any = await salesApi.fulfillmentBoard({ page: 1, page_size: 200, keyword: keyword.value || undefined })
    all.value = Array.isArray(r) ? r : r?.items || []
    page.value = 1
  } finally {
    loading.value = false
  }
}

onMounted(reload)
</script>
