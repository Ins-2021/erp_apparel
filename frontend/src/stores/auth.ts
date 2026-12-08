import { defineStore } from 'pinia'
import { get, post, setToken, getToken, clearToken } from '@/api/http'

export interface CurrentUser {
  account_id: string
  username: string
  display_name: string
  roles: string[]
  permissions: string[]
  employee_id: string | null
  must_change_password: boolean
}

interface LoginResp {
  token: string
  must_change_password: boolean
  display_name: string
  roles: string[]
  permissions: string[]
}

export const useAuthStore = defineStore('auth', {
  state: () => ({
    user: null as CurrentUser | null,
    loaded: false,
  }),
  getters: {
    isLoggedIn: (s) => !!s.user,
    isWorker: (s) =>
      !!s.user && s.user.roles.includes('WORKER') && s.user.roles.length === 1,
    displayName: (s) => s.user?.display_name || '',
  },
  actions: {
    async login(username: string, password: string) {
      const resp = await post<LoginResp>('/auth/login', { username, password })
      setToken(resp.token)
      await this.fetchMe()
      return resp
    },
    async fetchMe() {
      if (!getToken()) {
        this.user = null
        this.loaded = true
        return null
      }
      try {
        const me = await get<CurrentUser>('/auth/me')
        this.user = me
        this.loaded = true
        return me
      } catch (e) {
        this.user = null
        this.loaded = true
        throw e
      }
    },
    async logout() {
      try {
        await post('/auth/logout')
      } catch {
        /* ignore */
      }
      clearToken()
      this.user = null
    },
    has(perm: string): boolean {
      return !!this.user?.permissions?.includes(perm)
    },
    hasAny(...perms: string[]): boolean {
      return perms.some((p) => this.has(p))
    },
  },
})
