<template>
  <div class="cp-bg">
    <div class="cp-card">
      <h2>修改密码</h2>
      <p v-if="auth.mustChangePassword" class="muted tip">首次登录需先修改初始密码，完成后才能使用业务功能。</p>
      <el-form :model="form" :rules="rules" ref="formRef" label-position="top">
        <el-form-item label="当前密码" prop="old_password">
          <el-input v-model="form.old_password" type="password" show-password />
        </el-form-item>
        <el-form-item label="新密码" prop="new_password">
          <el-input v-model="form.new_password" type="password" show-password placeholder="至少 8 个字符" />
        </el-form-item>
        <el-form-item label="确认新密码" prop="confirm">
          <el-input v-model="form.confirm" type="password" show-password />
        </el-form-item>
        <div class="actions">
          <el-button v-if="!auth.mustChangePassword" @click="$router.back()">返回</el-button>
          <el-button type="primary" :loading="loading" @click="onSubmit">确认修改</el-button>
        </div>
      </el-form>
    </div>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage, type FormInstance } from 'element-plus'
import { authApi } from '@/api'
import { useAuthStore } from '@/store/auth'

const auth = useAuthStore()
const router = useRouter()
const formRef = ref<FormInstance>()
const loading = ref(false)
const form = reactive({ old_password: '', new_password: '', confirm: '' })

const rules = {
  old_password: [{ required: true, message: '请输入当前密码', trigger: 'blur' }],
  new_password: [
    { required: true, message: '请输入新密码', trigger: 'blur' },
    { min: 8, message: '密码至少 8 个字符', trigger: 'blur' },
  ],
  confirm: [
    {
      validator: (_r: any, v: string, cb: (e?: Error) => void) =>
        v === form.new_password ? cb() : cb(new Error('两次输入的密码不一致')),
      trigger: 'blur',
    },
  ],
}

async function onSubmit() {
  const ok = await formRef.value?.validate().catch(() => false)
  if (!ok) return
  loading.value = true
  try {
    await authApi.changePassword({ old_password: form.old_password, new_password: form.new_password })
    ElMessage.success('密码修改成功')
    await auth.fetchMe()
    if (auth.isWorkerOnly()) router.push('/m/report')
    else router.push('/dashboard')
  } finally {
    loading.value = false
  }
}
</script>

<style scoped>
.cp-bg {
  min-height: 100vh;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--bg);
  padding: 20px;
}
.cp-card {
  width: 100%;
  max-width: 380px;
  background: #fff;
  border-radius: 16px;
  padding: 28px;
  box-shadow: 0 12px 40px rgba(31, 35, 41, 0.1);
}
.cp-card h2 {
  margin: 0 0 8px;
}
.tip {
  font-size: 13px;
  margin-top: 0;
}
.actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
