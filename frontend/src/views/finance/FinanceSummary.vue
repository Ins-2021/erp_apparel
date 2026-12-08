<template>
  <div class="page-card">
    <div class="toolbar">
      <span class="title">财务总览</span>
      <div class="spacer" />
      <el-button :icon="Refresh" :loading="loading" @click="load">刷新</el-button>
    </div>

    <el-row :gutter="16" v-loading="loading">
      <el-col v-for="c in cards" :key="c.key" :xs="24" :sm="12" :md="8">
        <div class="fin-card" :style="{ background: c.bg }">
          <div class="fin-label">{{ c.label }}</div>
          <div class="fin-amount money">
            <span class="fin-symbol">￥</span>{{ data[c.key] ?? '0' }}
          </div>
          <div class="fin-sub">{{ c.sub }}</div>
        </div>
      </el-col>
    </el-row>

    <el-card shadow="never" style="margin-top: 16px">
      <template #header><b>明细汇总</b></template>
      <el-descriptions :column="2" border>
        <el-descriptions-item v-for="c in cards" :key="c.key" :label="c.label">
          <span class="money">￥{{ data[c.key] ?? '0' }}</span>
        </el-descriptions-item>
      </el-descriptions>
    </el-card>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Refresh } from '@element-plus/icons-vue'
import { financeApi } from '@/api'

const loading = ref(false)
const data = ref<any>({})

const cards = [
  { key: 'receivable_open', label: '应收未收', sub: '待收回款项', bg: 'linear-gradient(135deg,#1f6feb,#4d90fe)' },
  { key: 'payable_open', label: '应付未付', sub: '待支付款项', bg: 'linear-gradient(135deg,#f59e0b,#fbbf24)' },
  { key: 'receipt_total', label: '累计收款', sub: '收款累计金额', bg: 'linear-gradient(135deg,#10b981,#34d399)' },
  { key: 'payment_total', label: '累计付款', sub: '付款累计金额', bg: 'linear-gradient(135deg,#8b5cf6,#a78bfa)' },
  { key: 'expense_total', label: '费用合计', sub: '全部费用支出', bg: 'linear-gradient(135deg,#64748b,#94a3b8)' },
]

async function load() {
  loading.value = true
  try {
    data.value = await financeApi.summary()
  } finally {
    loading.value = false
  }
}

onMounted(load)
</script>

<style scoped>
.title {
  font-size: 16px;
  font-weight: 600;
}
.fin-card {
  color: #fff;
  border-radius: 10px;
  padding: 18px 20px;
  margin-bottom: 16px;
}
.fin-label {
  font-size: 14px;
  opacity: 0.9;
}
.fin-amount {
  font-size: 26px;
  font-weight: 700;
  margin: 8px 0 4px;
}
.fin-symbol {
  font-size: 16px;
  margin-right: 2px;
}
.fin-sub {
  font-size: 12px;
  opacity: 0.8;
}
</style>
