import axios, { type AxiosRequestConfig } from 'axios'
import { ElMessage } from 'element-plus'

const http = axios.create({
  baseURL: import.meta.env.VITE_API_BASE || '/api',
  timeout: 30000,
})

export const TOKEN_KEY = 'erp_token'

export function getToken(): string | null {
  return localStorage.getItem(TOKEN_KEY)
}

export function setToken(token: string) {
  localStorage.setItem(TOKEN_KEY, token)
}

export function clearToken() {
  localStorage.removeItem(TOKEN_KEY)
}

http.interceptors.request.use((config) => {
  const token = getToken()
  if (token) {
    ;(config.headers as any).Authorization = `Bearer ${token}`
  }
  return config
})

http.interceptors.response.use(
  (res) => res.data,
  async (err) => {
    const resp = err.response
    if (!resp) {
      ElMessage.error('网络异常，请稍后重试')
      return Promise.reject(err)
    }
    const body = resp.data || {}
    const code = body.code
    const message = body.message || '请求失败'

    if (resp.status === 401) {
      clearToken()
      const { default: router } = await import('@/router')
      if (router.currentRoute.value.path !== '/login') {
        router.push({ path: '/login', query: { redirect: router.currentRoute.value.fullPath } })
      }
      ElMessage.error(message)
    } else if (code === 'PASSWORD_CHANGE_REQUIRED') {
      const { default: router } = await import('@/router')
      router.push('/change-password')
      ElMessage.warning('首次登录需先修改初始密码')
    } else {
      ElMessage.error(message)
    }
    return Promise.reject(err)
  },
)

/** 统一请求封装：泛型返回后端 JSON。 */
export function request<T = any>(config: AxiosRequestConfig): Promise<T> {
  return http.request(config) as unknown as Promise<T>
}

export default http
