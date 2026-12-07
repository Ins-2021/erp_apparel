<template>
  <div class="page">
    <div class="page-header">
      <h2 class="page-title">工作台</h2>
    </div>

    <el-card shadow="never" class="welcome">
      <div class="hello">
        <div>
          <div class="name">你好，{{ auth.displayName }} 👋</div>
          <div class="muted">欢迎使用服装生产企业 ERP（生产 · 库存 · 采购 · 销售履约 · 基础财务）</div>
        </div>
        <div class="roles">
          <el-tag v-for="r in auth.roles" :key="r" type="primary" effect="plain">{{ roleName(r) }}</el-tag>
        </div>
      </div>
    </el-card>

    <el-row :gutter="12" class="cards">
      <el-col v-for="c in shortcuts" :key="c.path" :xs="12" :sm="8" :md="6">
        <el-card shadow="hover" class="shortcut" @click="$router.push(c.path)">
          <div class="icon">{{ c.icon }}</div>
          <div class="title">{{ c.title }}</div>
          <div class="muted desc">{{ c.desc }}</div>
        </el-card>
      </el-col>
    </el-row>

    <el-card shadow="never" class="perm">
      <template #header><b>当前账号权限</b>（服务端在每次读写时独立校验）</template>
      <el-tag v-for="p in auth.me?.permissions || []" :key="p" size="small" class="perm-tag">{{ p }}</el-tag>
      <span v-if="!auth.me?.permissions?.length" class="muted">无业务权限</span>
    </el-card>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const ROLE_NAMES: Record<string, string> = {
  ADMIN: '系统管理员',
  PROD_MANAGER: '生产主管',
  TEAM_LEADER: '组长',
  WORKER: '工人',
  FINANCE: '财务',
}
function roleName(r: string) {
  return ROLE_NAMES[r] || r
}

interface Shortcut {
  path: string
  title: string
  desc: string
  icon: string
  perm?: string
}

const ALL: Shortcut[] = [
  { path: '/production-orders', title: '生产单', desc: '按颜色 × 尺码下达计划', icon: '📋' },
  { path: '/reports', title: '报工与审核', desc: '扫码报工与合格/返修/报废拆分', icon: '✅' },
  { path: '/m/report', title: '手机报工', desc: '工人扫码或粘贴报工码', icon: '📱', perm: 'report_self' },
  { path: '/wage-settlements', title: '月度工资结算', desc: '按合格数量与有效单价汇总', icon: '💰', perm: 'wage_read' },
  { path: '/inventory/material-stocks', title: '材料库存', desc: '各仓结存与库存流水', icon: '📦' },
  { path: '/purchase/orders', title: '采购订单', desc: '确认并分批收货', icon: '🛒', perm: 'purchase_write' },
  { path: '/sales/orders', title: '销售订单', desc: '款号 × 颜色 × 尺码需求', icon: '🧾', perm: 'sales_write' },
  { path: '/finance', title: '基础财务', desc: '应收应付、收付款与对账', icon: '💳', perm: 'finance_read' },
]

const shortcuts = computed(() => ALL.filter((c) => !c.perm || auth.can(c.perm)))
</script>

<style scoped>
.welcome {
  margin-bottom: 12px;
  border-radius: 12px;
}
.hello {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}
.name {
  font-size: 18px;
  font-weight: 600;
  margin-bottom: 4px;
}
.roles {
  display: flex;
  gap: 6px;
}
.cards {
  margin-bottom: 4px;
}
.shortcut {
  cursor: pointer;
  margin-bottom: 12px;
  border-radius: 12px;
}
.shortcut .icon {
  font-size: 24px;
}
.shortcut .title {
  font-weight: 600;
  margin: 6px 0 2px;
}
.shortcut .desc {
  font-size: 12px;
}
.perm {
  border-radius: 12px;
}
.perm-tag {
  margin: 3px 6px 3px 0;
}
</style>
