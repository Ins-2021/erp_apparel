import axios, { type AxiosInstance, type AxiosRequestConfig } from 'axios'
import { ElMessage } from 'element-plus'

export interface Page<T> {
  items: T[]
  total: number
  page: number
  page_size: number
}

const TOKEN_KEY = 'erp_token'

export function getToken(): string | null {
  return localStorage.getItem(TOKEN_KEY)
}
export function setToken(token: string) {
  localStorage.setItem(TOKEN_KEY, token)
}
export function clearToken() {
  localStorage.removeItem(TOKEN_KEY)
}

const http: AxiosInstance = axios.create({
  baseURL: import.meta.env.VITE_API_BASE || '/api',
  timeout: 20000,
})

http.interceptors.request.use((config) => {
  const token = getToken()
  if (token) {
    config.headers = config.headers || {}
    config.headers.Authorization = `Bearer ${token}`
  }
  return config
})

// 后端统一错误结构： { error: { code, message } }
let redirecting = false
http.interceptors.response.use(
  (resp) => resp,
  (error) => {
    const status = error?.response?.status
    const data = error?.response?.data
    const code = data?.error?.code
    let message: string = data?.error?.message || error?.message || '请求失败'

    if (status === 401) {
      clearToken()
      if (!redirecting && !location.hash.includes('/login')) {
        redirecting = true
        ElMessage.error('登录已过期，请重新登录')
        setTimeout(() => {
          location.hash = '#/login'
          redirecting = false
        }, 300)
      }
      return Promise.reject(error)
    }

    if (status === 403 && code === 'FORBIDDEN' && /修改密码|改密/.test(message)) {
      // 首次登录未改密，跳转到改密页
      if (!location.hash.includes('/change-password')) {
        location.hash = '#/change-password'
      }
      ElMessage.warning(message)
      return Promise.reject(error)
    }

    ElMessage.error(message)
    return Promise.reject(error)
  },
)

export async function get<T = any>(url: string, params?: any): Promise<T> {
  const { data } = await http.get<T>(url, { params })
  return data
}
export async function post<T = any>(url: string, body?: any, config?: AxiosRequestConfig): Promise<T> {
  const { data } = await http.post<T>(url, body, config)
  return data
}
export async function patch<T = any>(url: string, body?: any): Promise<T> {
  const { data } = await http.patch<T>(url, body)
  return data
}
export async function del<T = any>(url: string): Promise<T> {
  const { data } = await http.delete<T>(url)
  return data
}

export default http
