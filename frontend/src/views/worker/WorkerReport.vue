<template>
  <div class="mobile-shell">
    <div class="page-header">
      <h2 class="page-title">手机报工</h2>
      <el-button link type="primary" @click="logout">退出登录</el-button>
    </div>

    <!-- 步骤 1：输入报工码 -->
    <div class="mobile-card" style="margin-bottom: 14px">
      <div class="step-title">1. 扫描 / 粘贴报工码</div>
      <el-input
        v-model="codeInput"
        placeholder="粘贴报工码或含报工码的链接"
        clearable
        size="large"
        @keyup.enter="resolveCode"
      />
      <div class="muted" style="font-size: 12px; margin: 8px 0">
        提示：摄像头扫码需在 HTTPS 环境下由原生能力提供，本页面仅支持手动输入或粘贴。
      </div>
      <el-button type="primary" :loading="resolving" :disabled="!codeInput" style="width: 100%" @click="resolveCode">
        解析报工码
      </el-button>

      <div v-if="info" class="resolved">
        <el-divider />
        <el-descriptions :column="1" border size="small">
          <el-descriptions-item label="生产单号">{{ info.order_no }}</el-descriptions-item>
          <el-descriptions-item label="款号">{{ info.style_no }} {{ info.style_name }}</el-descriptions-item>
          <el-descriptions-item label="颜色">{{ info.color_name }}</el-descriptions-item>
          <el-descriptions-item label="尺码">{{ info.size_name }}</el-descriptions-item>
        </el-descriptions>
      </div>
    </div>

    <!-- 步骤 2：填写报工信息 -->
    <div v-show="info" class="mobile-card" style="margin-bottom: 14px">
      <div class="step-title">2. 填写报工信息</div>
      <el-form :model="form" label-position="top">
        <el-form-item label="工序" required>
          <el-select v-model="form.process_id" placeholder="选择工序" style="width: 100%" size="large">
            <el-option v-for="p in info?.processes || []" :key="p.id" :label="p.name" :value="p.id" />
          </el-select>
        </el-form-item>
        <el-form-item label="数量">
          <el-input-number v-model="form.qty" :min="1" size="large" style="width: 100%" />
        </el-form-item>
        <el-form-item label="发生时间（可选）">
          <el-date-picker
            v-model="form.occurred_at"
            type="datetime"
            placeholder="默认为当前时间"
            style="width: 100%"
          />
        </el-form-item>
        <el-form-item label="备注（可选）">
          <el-input v-model="form.remark" type="textarea" />
        </el-form-item>
      </el-form>

      <div class="step-title">3. 提交</div>
      <el-button
        type="primary"
        size="large"
        style="width: 100%"
        :loading="submitting"
        :disabled="!form.process_id"
        @click="submit"
      >
        提交报工
      </el-button>

      <template v-if="result">
        <el-alert
          :type="result.ok ? 'success' : 'error'"
          :title="result.ok ? '报工成功' : '报工失败'"
          :description="result.message"
          :closable="false"
          show-icon
          style="margin-top: 12px"
        />
      </template>

      <el-button style="width: 100%; margin-top: 10px" @click="reset">重新填写</el-button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import { reportApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const router = useRouter()

const codeInput = ref('')
const info = ref<any>(null)
const resolving = ref(false)
const submitting = ref(false)
const result = ref<{ ok: boolean; message: string } | null>(null)

const form = reactive<any>({
  process_id: undefined,
  qty: 1,
  occurred_at: undefined,
  remark: '',
})

function parseCode(raw: string) {
  const s = raw.trim()
  if (!s) return ''
  try {
    if (s.includes('://') || s.startsWith('/')) {
      const u = new URL(s, window.location.origin)
      const q = u.searchParams.get('code')
      if (q) return q
      const parts = u.pathname.split('/').filter(Boolean)
      return parts[parts.length - 1] || s
    }
  } catch {
    /* 非 URL，按原始码处理 */
  }
  return s
}

async function resolveCode() {
  const code = parseCode(codeInput.value)
  if (!code) {
    ElMessage.warning('请输入报工码')
    return
  }
  resolving.value = true
  result.value = null
  try {
    const d = await reportApi.codeInfo(code)
    info.value = d
    Object.assign(form, { process_id: undefined, qty: 1, occurred_at: undefined, remark: '' })
  } catch {
    info.value = null
    /* 错误信息已由请求拦截器提示 */
  } finally {
    resolving.value = false
  }
}

async function submit() {
  if (!info.value) return
  if (!form.process_id) {
    ElMessage.warning('请选择工序')
    return
  }
  const qty = Number(form.qty) || 1
  if (qty <= 0) {
    ElMessage.warning('数量必须为正整数')
    return
  }
  submitting.value = true
  result.value = null
  try {
    const body: any = {
      code: info.value.code,
      process_id: form.process_id,
      qty,
      remark: form.remark,
      idempotency_key: crypto.randomUUID(),
    }
    if (form.occurred_at) body.occurred_at = new Date(form.occurred_at).toISOString()
    await reportApi.self(body)
    result.value = { ok: true, message: '报工已提交，可在报工记录中查看。' }
    form.qty = 1
    form.remark = ''
    form.occurred_at = undefined
  } catch (e: any) {
    result.value = { ok: false, message: e?.response?.data?.message || '提交失败，请重试。' }
  } finally {
    submitting.value = false
  }
}

function reset() {
  codeInput.value = ''
  info.value = null
  result.value = null
  Object.assign(form, { process_id: undefined, qty: 1, occurred_at: undefined, remark: '' })
}

async function logout() {
  await auth.logout()
  router.push('/login')
}
</script>

<style scoped>
.step-title {
  font-weight: 600;
  margin-bottom: 10px;
}
.resolved {
  margin-top: 4px;
}
</style>
