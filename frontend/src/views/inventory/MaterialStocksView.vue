<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">物料库存</h2>
    </div>

    <div class="toolbar">
      <el-select v-model="query.warehouse_id" placeholder="仓库" clearable style="width: 180px" @change="load(1)">
        <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
      </el-select>
      <el-button @click="load(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
      <el-button @click="openLedger()"><el-icon><Document /></el-icon>&nbsp;库存流水</el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="warehouse_name" label="仓库" min-width="140" />
      <el-table-column prop="material_code" label="物料编号" width="150" />
      <el-table-column prop="material_name" label="物料名称" min-width="140" />
      <el-table-column prop="unit" label="单位" width="90" />
      <el-table-column prop="qty" label="结存数量" width="140" align="right">
        <template #default="{ row }"><span class="num">{{ row.qty }}</span></template>
      </el-table-column>
      <el-table-column label="操作" width="120" fixed="right">
        <template #default="{ row }">
          <el-button link type="primary" @click="openLedger(row)">查看流水</el-button>
        </template>
      </el-table-column>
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

    <el-drawer v-model="ledgerOpen" title="库存流水" size="60%">
      <div class="toolbar">
        <el-select v-model="ledgerQuery.warehouse_id" placeholder="仓库" clearable style="width: 170px" @change="loadLedger(1)">
          <el-option v-for="w in warehouses" :key="w.id" :label="`${w.code} ${w.name}`" :value="w.id" />
        </el-select>
        <el-select v-model="ledgerQuery.material_id" placeholder="物料" clearable filterable style="width: 220px" @change="loadLedger(1)">
          <el-option v-for="m in materials" :key="m.id" :label="`${m.code} ${m.name}`" :value="m.id" />
        </el-select>
        <el-button @click="loadLedger(1)"><el-icon><Search /></el-icon>&nbsp;查询</el-button>
      </div>

      <el-table :data="ledgerRows" v-loading="ledgerLoading" border stripe>
        <el-table-column prop="created_at" label="时间" width="170">
          <template #default="{ row }">{{ fmtTime(row.created_at) }}</template>
        </el-table-column>
        <el-table-column label="方向" width="80">
          <template #default="{ row }">
            <el-tag :type="row.direction === 'IN' ? 'success' : 'danger'" size="small">
              {{ row.direction === 'IN' ? '入库' : '出库' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="qty" label="变动数量" width="120" align="right">
          <template #default="{ row }"><span class="num">{{ row.qty }}</span></template>
        </el-table-column>
        <el-table-column prop="balance_after" label="结存" width="110" align="right">
          <template #default="{ row }"><span class="num">{{ row.balance_after }}</span></template>
        </el-table-column>
        <el-table-column prop="source_type" label="来源类型" width="170" />
        <el-table-column prop="source_no" label="单据号" min-width="150" />
        <el-table-column prop="remark" label="备注" min-width="120" />
        <template #empty><span class="muted">暂无数据</span></template>
      </el-table>

      <div class="pager">
        <el-pagination
          layout="total, prev, pager, next"
          :total="ledgerTotal"
          :page-size="ledgerQuery.page_size"
          :current-page="ledgerQuery.page"
          @current-change="loadLedger"
        />
      </div>
    </el-drawer>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { inventoryApi, masterApi } from '@/api'

const warehouses = ref<any[]>([])
const materials = ref<any[]>([])

const rows = ref<any[]>([])
const total = ref(0)
const loading = ref(false)
const query = reactive({ page: 1, page_size: 20, warehouse_id: undefined as string | undefined })

const ledgerOpen = ref(false)
const ledgerRows = ref<any[]>([])
const ledgerTotal = ref(0)
const ledgerLoading = ref(false)
const ledgerQuery = reactive({ page: 1, page_size: 20, warehouse_id: undefined as string | undefined, material_id: undefined as string | undefined })

function fmtTime(t?: string) {
  return t ? new Date(t).toLocaleString('zh-CN') : '-'
}

async function load(page = query.page) {
  query.page = page
  loading.value = true
  try {
    const res = await inventoryApi.materialStocks(query)
    rows.value = res.items
    total.value = res.total
  } finally {
    loading.value = false
  }
}

async function loadLedger(page = ledgerQuery.page) {
  ledgerQuery.page = page
  ledgerLoading.value = true
  try {
    const res = await inventoryApi.materialLedger(ledgerQuery)
    ledgerRows.value = res.items
    ledgerTotal.value = res.total
  } finally {
    ledgerLoading.value = false
  }
}

function openLedger(row?: any) {
  ledgerQuery.page = 1
  ledgerQuery.warehouse_id = row?.warehouse_id ?? query.warehouse_id
  ledgerQuery.material_id = row?.material_id ?? undefined
  ledgerOpen.value = true
  loadLedger(1)
}

async function loadRefs() {
  warehouses.value = await masterApi.all('warehouses')
  materials.value = await masterApi.all('materials')
}

load(1)
loadRefs()
</script>
