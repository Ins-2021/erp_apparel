<template>
  <el-container class="layout">
    <el-aside :width="collapsed ? '64px' : '220px'" class="aside">
      <div class="logo">
        <span class="logo-mark">服</span>
        <span v-if="!collapsed" class="logo-text">生产 ERP</span>
      </div>
      <el-menu
        :default-active="activeMenu"
        :collapse="collapsed"
        router
        class="menu"
        background-color="#1f2937"
        text-color="#cbd5e1"
        active-text-color="#ffffff"
      >
        <el-menu-item index="/dashboard">
          <el-icon><HomeFilled /></el-icon>
          <template #title>工作台</template>
        </el-menu-item>

        <el-sub-menu v-for="g in visibleGroups" :key="g.title" :index="g.title">
          <template #title>
            <el-icon><component :is="g.icon" /></el-icon>
            <span>{{ g.title }}</span>
          </template>
          <el-menu-item v-for="it in g.items" :key="it.route" :index="'/' + it.route">
            <el-icon><component :is="it.icon || 'Document'" /></el-icon>
            <template #title>{{ it.title }}</template>
          </el-menu-item>
        </el-sub-menu>
      </el-menu>
    </el-aside>

    <el-container>
      <el-header class="header">
        <el-icon class="collapse-btn" @click="collapsed = !collapsed">
          <Fold v-if="!collapsed" />
          <Expand v-else />
        </el-icon>
        <span class="page-title">{{ route.meta.title || '工作台' }}</span>
        <div class="spacer" />
        <el-dropdown @command="onCommand">
          <span class="user">
            {{ auth.displayName }}
            <el-tag size="small" type="info" style="margin-left: 6px">{{ roleLabel }}</el-tag>
            <el-icon><ArrowDown /></el-icon>
          </span>
          <template #dropdown>
            <el-dropdown-menu>
              <el-dropdown-item command="password">修改密码</el-dropdown-item>
              <el-dropdown-item command="logout" divided>退出登录</el-dropdown-item>
            </el-dropdown-menu>
          </template>
        </el-dropdown>
      </el-header>

      <el-main class="main">
        <router-view v-slot="{ Component }">
          <keep-alive :max="6">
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
import { useAuthStore } from '@/stores/auth'
import { NAV } from '@/nav'

const auth = useAuthStore()
const route = useRoute()
const router = useRouter()
const collapsed = ref(false)

const activeMenu = computed(() => route.path)

const visibleGroups = computed(() =>
  NAV.map((g) => ({
    ...g,
    items: g.items.filter((it) => !it.perm || auth.has(it.perm)),
  })).filter((g) => g.items.length > 0),
)

const ROLE_LABELS: Record<string, string> = {
  ADMIN: '管理员',
  PROD_MANAGER: '生产主管',
  TEAM_LEADER: '组长',
  WORKER: '工人',
  FINANCE: '财务',
}
const roleLabel = computed(() => (auth.user?.roles || []).map((r) => ROLE_LABELS[r] || r).join(' / '))

async function onCommand(cmd: string) {
  if (cmd === 'password') {
    router.push({ name: 'change-password' })
  } else if (cmd === 'logout') {
    await ElMessageBox.confirm('确认退出登录？', '提示', { type: 'warning' })
    await auth.logout()
    router.push({ name: 'login' })
  }
}
</script>

<style scoped>
.layout {
  height: 100vh;
}
.aside {
  background: #1f2937;
  transition: width 0.2s;
  overflow-x: hidden;
}
.logo {
  height: 56px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 16px;
  color: #fff;
  font-weight: 700;
}
.logo-mark {
  display: inline-flex;
  width: 28px;
  height: 28px;
  border-radius: 6px;
  background: var(--erp-primary);
  align-items: center;
  justify-content: center;
  font-size: 15px;
}
.menu {
  border-right: none;
}
.header {
  display: flex;
  align-items: center;
  gap: 10px;
  background: #fff;
  border-bottom: 1px solid #e5e7eb;
}
.collapse-btn {
  cursor: pointer;
  font-size: 18px;
}
.page-title {
  font-size: 16px;
  font-weight: 600;
}
.spacer {
  flex: 1;
}
.user {
  display: flex;
  align-items: center;
  cursor: pointer;
  outline: none;
}
.main {
  padding: 16px;
  overflow: auto;
}
</style>
