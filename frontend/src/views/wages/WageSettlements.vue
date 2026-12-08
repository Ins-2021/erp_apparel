<template>
  <div class="page-card">
    <div class="toolbar">
      <el-date-picker
        v-model="month"
        type="month"
        placeholder="选择月份"
        value-format="YYYY-MM"
        style="width: 160px"
      />
      <el-select
        v-model="status"
        placeholder="全部状态"
        clearable
        style="width: 160px"
        @change="reload"
      >
        <el-option label="待审核" value="PENDING_REVIEW" />
        <el-option label="已锁定" value="LOCKED" />
      </el-select>
      <el-button :icon="Refresh" @click="reload">刷新</el-button>
      <div class="spacer" />
      <el-button
        v-if="auth.has('manage_wage_settlement')"
        type="primary"
        :icon="Plus"
        :loading="generating"
        @click="generate"
      >
        生成结算
      </el-button>
    </div>

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="settlement_no" label="结算单号" min-width="150" />
      <el-table-column prop="month" label="月份" width="110" />
      <el-table-column label="明细数" width="100">
        <template #default="{ row }">{{ row.item_count }}</template>
      </el-table-column>
      <el-table-column label="总金额" min-width="130">
        <template #default="{ row }">
          <span class="money">￥{{ row.total_amount }}</span>
        </template>
      </el-table-column>
      <el-table-column label="状态" width="110">
        <template #default="{ row }">
          <el-tag :type="statusType(row.status)" size="small">{{ statusLabel(row.status) }}</el-tag>
        </template>
      </el-table-column>
      <el-table-column label="生成时间" min-width="170">
        <template #default="{ row }">{{ fmt(row.generated_at) }}</template>
      </el-table-column>
      <el-table-column label="操作" width="180" fixed="right">
        <template #default="{ row }">
          <el-button size="small" @click="detail(row)">详情</el-button>
          <el-button
            v-if="row.status === 'PENDING_REVIEW' && auth.has('manage_wage_settlement')"
            size="small"
            type="warning"
            @click="lock(row)"
          >
            锁定
          </el-button>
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
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Plus, Refresh } from '@element-plus/icons-vue'
import { wageApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()

const rows = ref<any[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const month = ref('')
const status = ref('')
const loading = ref(false)
const generating = ref(false)

function fmt(v: any) {
  if (!v) return '-'
  return new Date(v).toLocaleString('zh-CN', { hour12: false })
}
function statusLabel(s: string) {
  return s === 'PENDING_REVIEW' ? '待审核' : s === 'LOCKED' ? '已锁定' : s
}
function statusType(s: string) {
  return s === 'LOCKED' ? 'success' : 'warning'
}

function onPage(p: number) {
  page.value = p
  reload()
}

async function reload() {
  loading.value = true
  try {
    const r = await wageApi.settlements({
      page: page.value,
      page_size: pageSize.value,
      status: status.value || undefined,
    })
    rows.value = r.items
    total.value = r.total
  } finally {
    loading.value = false
  }
}

async function generate() {
  if (!month.value) {
    ElMessage.warning('请先选择月份')
    return
  }
  generating.value = true
  try {
    const r: any = await wageApi.generate(month.value)
    ElMessage.success(
      `已生成结算单 ${r?.settlement_no || ''}，明细 ${r?.item_count ?? 0} 条，合计 ￥${r?.total_amount ?? '0'}`,
    )
    page.value = 1
    await reload()
  } finally {
    generating.value = false
  }
}

function detail(row: any) {
  router.push({ name: 'wage-settlement-detail', params: { id: row.id } })
}

async function lock(row: any) {
  try {
    await ElMessageBox.confirm(`确认锁定结算单 ${row.settlement_no}？锁定后不可再修改明细。`, '提示', {
      type: 'warning',
    })
  } catch {
    return
  }
  await wageApi.lock(row.id)
  ElMessage.success('已锁定')
  await reload()
}

onMounted(reload)
</script>
