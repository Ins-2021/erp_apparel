<template>
  <div>
    <el-card class="welcome">
      <div class="welcome-row">
        <div>
          <h2>{{ greeting }}，{{ auth.displayName }}</h2>
          <p class="muted">当前时间（北京时间）：{{ nowText }}</p>
        </div>
        <el-tag v-for="r in auth.user?.roles" :key="r" size="large" type="primary" effect="dark">
          {{ r }}
        </el-tag>
      </div>
    </el-card>

    <el-row :gutter="16" style="margin-top: 16px">
      <el-col :span="6" v-for="c in cards" :key="c.title" @click="c.route && go(c.route)">
        <el-card class="stat" :class="{ clickable: !!c.route }">
          <div class="stat-icon" :style="{ background: c.color }">
            <el-icon :size="22"><component :is="c.icon" /></el-icon>
          </div>
          <div class="stat-body">
            <div class="stat-title">{{ c.title }}</div>
            <div class="stat-value">{{ c.value }}</div>
          </div>
        </el-card>
      </el-col>
    </el-row>

    <el-row :gutter="16" style="margin-top: 16px">
      <el-col :span="12">
        <el-card>
          <template #header><b>财务概览</b></template>
          <el-descriptions :column="1" border v-if="finance">
            <el-descriptions-item label="应收未收">
              <span class="money">￥{{ finance.receivable_open }}</span>
            </el-descriptions-item>
            <el-descriptions-item label="应付未付">
              <span class="money">￥{{ finance.payable_open }}</span>
            </el-descriptions-item>
            <el-descriptions-item label="累计收款">
              <span class="money">￥{{ finance.receipt_total }}</span>
            </el-descriptions-item>
            <el-descriptions-item label="累计付款">
              <span class="money">￥{{ finance.payment_total }}</span>
            </el-descriptions-item>
            <el-descriptions-item label="费用合计">
              <span class="money">￥{{ finance.expense_total }}</span>
            </el-descriptions-item>
          </el-descriptions>
          <el-empty v-else :image-size="60" description="无财务查看权限" />
        </el-card>
      </el-col>
      <el-col :span="12">
        <el-card>
          <template #header><b>待办提醒</b></template>
          <el-empty :image-size="60" description="暂无待办" />
        </el-card>
      </el-col>
    </el-row>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useAuthStore } from '@/stores/auth'
import { financeApi } from '@/api'

const auth = useAuthStore()
const router = useRouter()
const finance = ref<any>(null)

const greeting = computed(() => {
  const h = new Date().getHours()
  if (h < 6) return '夜深了'
  if (h < 12) return '早上好'
  if (h < 14) return '中午好'
  if (h < 18) return '下午好'
  return '晚上好'
})

const nowText = computed(() =>
  new Date().toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai', hour12: false }),
)

const cards = computed(() => {
  const list: any[] = []
  if (auth.has('manage_production'))
    list.push({ title: '生产管理', value: '生产单 / 裁床 / 报工', icon: 'Operation', color: '#1f6feb', route: 'production-orders' })
  if (auth.has('manage_wage_settlement'))
    list.push({ title: '工资结算', value: '计件与月度结算', icon: 'Wallet', color: '#10b981', route: 'wage-settlements' })
  if (auth.has('manage_inventory'))
    list.push({ title: '仓储管理', value: '材料与成品库存', icon: 'Box', color: '#f59e0b', route: 'material-stocks' })
  if (auth.has('manage_sales'))
    list.push({ title: '销售发货', value: '配货 / 发货 / 履约', icon: 'Sell', color: '#8b5cf6', route: 'fulfillment-board' })
  if (auth.has('manage_account'))
    list.push({ title: '系统管理', value: '账号 / 角色 / 基础资料', icon: 'Setting', color: '#64748b', route: 'accounts' })
  return list
})

function go(name: string) {
  router.push({ name })
}

onMounted(async () => {
  if (auth.has('manage_finance') || auth.has('confirm_finance') || auth.has('view_all_data')) {
    try {
      finance.value = await financeApi.summary()
    } catch {
      /* ignore */
    }
  }
})
</script>

<style scoped>
.welcome-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.welcome h2 {
  margin: 0 0 4px;
}
.stat {
  display: flex;
  align-items: center;
  gap: 12px;
}
.stat.clickable {
  cursor: pointer;
}
.stat-icon {
  width: 46px;
  height: 46px;
  border-radius: 10px;
  color: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
}
.stat-title {
  font-weight: 600;
}
.stat-value {
  font-size: 12px;
  color: #909399;
}
:deep(.el-card__body) {
  display: flex;
}
</style>
