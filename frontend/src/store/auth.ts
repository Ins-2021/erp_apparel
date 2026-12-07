import { defineStore } from 'pinia'
import { authApi, type MeResp } from '@/api'
import { clearToken, setToken } from '@/api/http'

export const useAuthStore = defineStore('auth', {
  state: () => ({
    me: null as MeResp | null,
    loaded: false,
  }),
  getters: {
    isLoggedIn: (s) => !!s.me,
    displayName: (s) => s.me?.display_name || '',
    roles: (s) => s.me?.roles || [],
    mustChangePassword: (s) => !!s.me?.must_change_password,
  },
  actions: {
    async login(username: string, password: string) {
      const res = await authApi.login({ username, password })
      setToken(res.token)
      await this.fetchMe()
      return res
    },
    async fetchMe() {
      this.me = await authApi.me()
      this.loaded = true
      return this.me
    },
    async logout() {
      try {
        await authApi.logout()
      } catch {
        /* 忽略登出接口错误 */
      }
      clearToken()
      this.me = null
    },
    /** 是否拥有某权限（服务端仍会独立校验，前端仅用于展示控制）。 */
    can(perm: string): boolean {
      return !!this.me?.permissions.includes(perm)
    },
    /** 是否仅具备工人角色（用于引导至手机端报工）。 */
    isWorkerOnly(): boolean {
      const roles = this.me?.roles || []
      return roles.includes('WORKER') && roles.every((r) => r === 'WORKER')
    },
  },
})
