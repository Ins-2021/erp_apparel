<template>
  <div class="cp-wrap">
    <el-card class="cp-card">
      <template #header>
        <b>修改密码</b>
      </template>
      <p v-if="auth.user?.must_change_password" class="muted warn">
        为保障账号安全，首次登录必须修改初始密码后才能使用系统。
      </p>
      <el-form :model="form" :rules="rules" ref="formRef" label-width="90px" @submit.prevent>
        <el-form-item label="原密码" prop="old_password">
          <el-input v-model="form.old_password" type="password" show-password />
        </el-form-item>
        <el-form-item label="新密码" prop="new_password">
          <el-input v-model="form.new_password" type="password" show-password />
        </el-form-item>
        <el-form-item label="确认新密码" prop="confirm">
          <el-input v-model="form.confirm" type="password" show-password />
        </el-form-item>
      </el-form>
      <div style="text-align: right">
        <el-button @click="cancel">返回</el-button>
        <el-button type="primary" :loading="loading" @click="submit">提交</el-button>
      </div>
    </el-card>
  </div>
</template>

<script setup lang="ts">
import { reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ElMessage } from 'element-plus'
import type { FormInstance, FormRules } from 'element-plus'
import { authApi } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()
const formRef = ref<FormInstance>()
const loading = ref(false)

const form = reactive({ old_password: '', new_password: '', confirm: '' })
const rules: FormRules = {
  old_password: [{ required: true, message: '请输入原密码', trigger: 'blur' }],
  new_password: [
    { required: true, message: '请输入新密码', trigger: 'blur' },
    { min: 8, message: '新密码至少 8 位', trigger: 'blur' },
  ],
  confirm: [
    {
      validator: (_r, v, cb) => (v === form.new_password ? cb() : cb(new Error('两次输入不一致'))),
      trigger: 'blur',
    },
  ],
}

async function submit() {
  if (!formRef.value) return
  await formRef.value.validate(async (ok) => {
    if (!ok) return
    loading.value = true
    try {
      await authApi.changePassword(form.old_password, form.new_password)
      ElMessage.success('密码已修改')
      await auth.fetchMe()
      router.push({ name: auth.isWorker ? 'worker' : 'dashboard' })
    } finally {
      loading.value = false
    }
  })
}

function cancel() {
  if (auth.user?.must_change_password) {
    ElMessage.warning('首次登录须先修改密码')
    return
  }
  router.back()
}
</script>

<style scoped>
.cp-wrap {
  height: 100vh;
  display: flex;
  align-items: center;
  justify-content: center;
  background: #f5f7fa;
}
.cp-card {
  width: 420px;
}
.warn {
  color: #e6a23c;
  margin-top: 0;
}
</style>
