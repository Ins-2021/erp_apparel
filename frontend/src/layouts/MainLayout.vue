<template>
  <el-container class="layout">
    <el-aside width="220px" class="aside" :class="{ collapsed }">
      <div class="brand" @click="go('/dashboard')">
        <span class="logo">👕</span>
        <span v-show="!collapsed" class="brand-text">服装 ERP</span>
      </div>
      <el-scrollbar>
        <el-menu :default-active="activeMenu" :collapse="collapsed" router class="menu" :collapse-transition="false">
          <el-menu-item index="/dashboard">
            <el-icon><HomeFilled /></el-icon>
            <template #title>工作台</template>
          </el-menu-item>

          <el-sub-menu v-if="showProduction" index="prod">
            <template #title><el-icon><Files /></el-icon><span>生产</span></template>
            <el-menu-item index="/production-orders">生产单</el-menu-item>
            <el-menu-item v-if="can('cutting_read')" index="/cutting-tasks">裁床登记</el-menu-item>
            <el-menu-item index="/reports">报工与审核</el-menu-item>
            <el-menu-item v-if="can('rework_write')" index="/rework">返工任务</el-menu-item>
          </el-sub-menu>

          <el-sub-menu v-if="can('wage_read') || can('wage_manage')" index="wage">
            <template #title><el-icon><Money /></el-icon><span>计件工资</span></template>
            <el-menu-item index="/piece-rates">计件单价</el-menu-item>
            <el-menu-item index="/wage-settlements">月度结算</el-menu-item>
          </el-sub-menu>

          <el-sub-menu v-if="showInventory" index="inv">
            <template #title><el-icon><Box /></el-icon><span>库存</span></template>
            <el-menu-item index="/inventory/material-stocks">材料库存</el-menu-item>
            <el-menu-item v-if="can('inventory_write')" index="/inventory/transfers">仓间调拨</el-menu-item>
          </el-sub-menu>

          <el-sub-menu v-if="can('purchase_write')" index="purchase">
            <template #title><el-icon><ShoppingCart /></el-icon><span>采购</span></template>
            <el-menu-item index="/purchase/orders">采购订单</el-menu-item>
            <el-menu-item index="/purchase/receipts">采购收货</el-menu-item>
          </el-sub-menu>

          <el-menu-item v-if="can('outsource_write')" index="/outsource">
            <el-icon><Connection /></el-icon>
            <template #title>外协加工</template>
          </el-menu-item>
          <el-menu-item v-if="can('finished_write')" index="/finished-inbounds">
            <el-icon><GoodsFilled /></el-icon>
            <template #title>成品入库</template>
          </el-menu-item>

          <el-sub-menu v-if="can('sales_write')" index="sales">
            <template #title><el-icon><Sell /></el-icon><span>销售履约</span></template>
            <el-menu-item index="/sales/orders">销售订单</el-menu-item>
            <el-menu-item index="/sales/shipments">发货</el-menu-item>
            <el-menu-item index="/sales/fulfillment">履约看板</el-menu-item>
            <el-menu-item index="/returns">退货与换货</el-menu-item>
          </el-sub-menu>

          <el-menu-item v-if="can('finance_read') || can('finance_write')" index="/finance">
            <el-icon><Coin /></el-icon>
            <template #title>基础财务</template>
          </el-menu-item>

          <el-sub-menu v-if="showBase" index="base">
            <template #title><el-icon><Setting /></el-icon><span>基础资料</span></template>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/styles">款号</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/colors">颜色</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/sizes">尺码</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/processes">工序</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/materials">物料</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/warehouses">仓库</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/suppliers">供应商</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/customers">客户</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/outsource_partners">外协加工方</el-menu-item>
            <el-menu-item v-if="can('masterdata_write')" index="/masterdata/groups">组别</el-menu-item>
            <el-menu-item index="/employees">员工</el-menu-item>
            <el-menu-item v-if="can('account_manage')" index="/accounts">账号与角色</el-menu-item>
          </el-sub-menu>
        </el-menu>
      </el-scrollbar>
    </el-aside>

    <el-container>
      <el-header class="header">
        <div class="left">
          <el-button text @click="collapsed = !collapsed">
            <el-icon><Fold v-if="!collapsed" /><Expand v-else /></el-icon>
          </el-button>
          <span class="page-name">{{ pageTitle }}</span>
        </div>
        <div class="right">
          <el-tag v-for="r in auth.roles" :key="r" size="small" type="info" class="role-tag">{{ roleName(r) }}</el-tag>
          <el-button v-if="can('report_self')" size="small" @click="go('/m/report')">
            <el-icon><Cellphone /></el-icon>&nbsp;手机报工
          </el-button>
          <el-dropdown @command="onCommand">
            <span class="user">
              {{ auth.displayName }}
              <el-icon><ArrowDown /></el-icon>
            </span>
            <template #dropdown>
              <el-dropdown-menu>
                <el-dropdown-item command="password">修改密码</el-dropdown-item>
                <el-dropdown-item command="logout" divided>退出登录</el-dropdown-item>
              </el-dropdown-menu>
            </template>
          </el-dropdown>
        </div>
      </el-header>
      <el-main class="main">
        <router-view v-slot="{ Component }">
          <keep-alive :max="5">
            <component :is="Component" />
          </keep-alive>
        </router-view>
      </el-main>
    </el-container>
  </el-container>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ElMessageBox } from 'element-plus'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const route = useRoute()
const router = useRouter()
const collapsed = ref(false)

function can(perm: string) {
  return auth.can(perm)
}

const showProduction = computed(
  () => can('production_read_all') || can('production_read_group') || can('report_review') || can('report_self'),
)
const showInventory = computed(() => can('inventory_write') || can('production_read_all'))
const showBase = computed(
  () =>
    can('masterdata_write') ||
    can('account_manage') ||
    can('production_read_all') ||
    can('production_read_group'),
)

const activeMenu = computed(() => route.path)

const TITLES: Record<string, string> = {
  '/dashboard': '工作台',
  '/production-orders': '生产单',
  '/cutting-tasks': '裁床登记',
  '/reports': '报工与审核',
  '/rework': '返工任务',
  '/piece-rates': '计件单价',
  '/wage-settlements': '月度工资结算',
  '/inventory/material-stocks': '材料库存',
  '/inventory/transfers': '仓间调拨',
  '/purchase/orders': '采购订单',
  '/purchase/receipts': '采购收货',
  '/outsource': '外协加工',
  '/finished-inbounds': '成品入库',
  '/sales/orders': '销售订单',
  '/sales/shipments': '发货',
  '/sales/fulfillment': '履约看板',
  '/returns': '退货与换货',
  '/finance': '基础财务',
  '/employees': '员工',
  '/accounts': '账号与角色',
}
const KIND_TITLES: Record<string, string> = {
  styles: '款号',
  colors: '颜色',
  sizes: '尺码',
  processes: '工序',
  materials: '物料',
  warehouses: '仓库',
  suppliers: '供应商',
  customers: '客户',
  outsource_partners: '外协加工方',
  groups: '组别',
}

const pageTitle = computed(() => {
  if (route.name === 'masterdata') return KIND_TITLES[route.params.kind as string] || '基础资料'
  if (route.name === 'production-order-detail') return '生产单详情'
  return TITLES[route.path] || '服装 ERP'
})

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

function go(path: string) {
  router.push(path)
}

async function onCommand(cmd: string) {
  if (cmd === 'password') {
    router.push('/change-password')
  } else if (cmd === 'logout') {
    await ElMessageBox.confirm('确定退出登录？', '提示', { type: 'warning' })
    await auth.logout()
    router.push('/login')
  }
}
</script>

<style scoped>
.layout {
  height: 100vh;
}
.aside {
  background: #fff;
  border-right: 1px solid #ebeef5;
  transition: width 0.2s;
  overflow: hidden;
}
.brand {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 56px;
  padding: 0 18px;
  font-weight: 700;
  font-size: 17px;
  color: var(--brand);
  cursor: pointer;
  border-bottom: 1px solid #f0f2f5;
}
.logo {
  font-size: 20px;
}
.menu {
  border-right: none;
}
.header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  background: #fff;
  border-bottom: 1px solid #ebeef5;
}
.left {
  display: flex;
  align-items: center;
  gap: 6px;
}
.page-name {
  font-weight: 600;
}
.right {
  display: flex;
  align-items: center;
  gap: 10px;
}
.role-tag {
  margin-right: 2px;
}
.user {
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  outline: none;
}
.main {
  background: var(--bg);
  padding: 0;
}
</style>
