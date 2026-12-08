<template>
  <div class="page-card">
    <div class="toolbar">
      <span class="title">角色权限</span>
      <div class="spacer" />
      <el-button :icon="Refresh" :loading="loading" @click="load">刷新</el-button>
    </div>

    <el-alert
      type="info"
      :closable="false"
      show-icon
      title="以下为系统内置角色及其权限范围，角色权限由后端固定配置，暂不支持在线编辑。"
      style="margin-bottom: 12px"
    />

    <el-table :data="rows" v-loading="loading" border stripe>
      <el-table-column prop="code" label="角色标识" min-width="160" />
      <el-table-column label="角色名称" min-width="140">
        <template #default="{ row }">{{ row.name || roleLabel(row.code) }}</template>
      </el-table-column>
      <el-table-column label="权限说明" min-width="320">
        <template #default="{ row }">
          <span>{{ scopeText(row.code) }}</span>
        </template>
      </el-table-column>
      <template #empty><el-empty description="暂无角色数据" /></template>
    </el-table>

    <el-row :gutter="16" style="margin-top: 16px">
      <el-col v-for="c in ROLE_CARDS" :key="c.code" :xs="24" :sm="12" :md="8">
        <el-card shadow="never" class="role-card">
          <div class="role-head">
            <el-tag type="primary" effect="dark">{{ c.code }}</el-tag>
            <b>{{ c.name }}</b>
          </div>
          <ul class="role-scope">
            <li v-for="(s, i) in c.scope" :key="i">{{ s }}</li>
          </ul>
        </el-card>
      </el-col>
    </el-row>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Refresh } from '@element-plus/icons-vue'
import { accountApi } from '@/api'

const loading = ref(false)
const rows = ref<any[]>([])

const ROLE_LABELS: Record<string, string> = {
  ADMIN: '管理员',
  PROD_MANAGER: '生产主管',
  TEAM_LEADER: '组长',
  WORKER: '工人',
  FINANCE: '财务',
}

const ROLE_SCOPES: Record<string, string> = {
  ADMIN: '全部权限（系统管理、基础资料、生产、仓储、采购、销售、财务等所有模块）',
  PROD_MANAGER: '生产管理与基础资料（生产单、裁床、外协、基础资料维护）',
  TEAM_LEADER: '组内审核（本组报工审核、返工处理）',
  WORKER: '报工（扫码/输入报工码提交报工）',
  FINANCE: '财务管理（应收应付、收付款与核销、费用、财务汇总）',
}

const ROLE_CARDS = [
  { code: 'ADMIN', name: '管理员', scope: ['全部模块权限', '系统管理与基础资料', '账号与角色管理'] },
  { code: 'PROD_MANAGER', name: '生产主管', scope: ['生产管理', '基础资料维护', '采购与仓储'] },
  { code: 'TEAM_LEADER', name: '组长', scope: ['组内报工审核', '返工任务处理'] },
  { code: 'WORKER', name: '工人', scope: ['扫码/输入报工码报工', '查看本人报工记录'] },
  { code: 'FINANCE', name: '财务', scope: ['应收应付管理', '收付款与核销', '费用与财务汇总'] },
]

function roleLabel(code: string) {
  return ROLE_LABELS[code] || code
}
function scopeText(code: string) {
  return ROLE_SCOPES[code] || '—'
}

async function load() {
  loading.value = true
  try {
    rows.value = await accountApi.roles()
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
.role-card {
  margin-bottom: 16px;
}
.role-head {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 8px;
}
.role-scope {
  margin: 0;
  padding-left: 18px;
  color: #606266;
  font-size: 13px;
  line-height: 1.9;
}
</style>
