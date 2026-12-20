import { create } from 'zustand'

import { logout, queryClient, refresh as refreshCall, type RefreshResult } from '@/shared/api'

import { readClaims, type Role } from '../lib/jwt'

type SessionState = {
  // 'unavailable': the refresh endpoint could not be reached, the session may still be valid.
  status: 'restoring' | 'unavailable' | 'anonymous' | 'authenticated'
  role: Role
  email: string | null
  userId: string | null
  accessToken: string | null
  signIn: (accessToken: string) => void
  signOut: () => Promise<void>
  refresh: () => Promise<RefreshResult>
  restore: () => Promise<void>
}

const ANONYMOUS = {
  status: 'anonymous',
  role: 'user',
  email: null,
  userId: null,
  accessToken: null,
} as const

// Bumped on every sign-out so a refresh started before it cannot bring the session back.
let epoch = 0
let inflight: Promise<RefreshResult> | null = null

export const useSessionStore = create<SessionState>()((set, get) => {
  const doRefresh = async (): Promise<RefreshResult> => {
    const started = epoch
    try {
      const { data, response } = await refreshCall()
      if (started !== epoch) {
        return 'denied'
      }
      if (!data) {
        return response?.status === 401 || response?.status === 403 ? 'denied' : 'unavailable'
      }
      get().signIn(data.access_token)
      return get().status === 'authenticated' ? 'ok' : 'denied'
    } finally {
      if (started === epoch) {
        inflight = null
      }
    }
  }

  return {
    status: 'restoring',
    role: 'user',
    email: null,
    userId: null,
    accessToken: null,
    signIn: (accessToken) => {
      const claims = readClaims(accessToken)
      set(claims ? { status: 'authenticated', ...claims, accessToken } : ANONYMOUS)
    },
    signOut: async () => {
      epoch += 1
      inflight = null
      try {
        await logout()
      } finally {
        clearSession()
      }
    },
    refresh: () => {
      inflight ??= doRefresh()
      return inflight
    },
    restore: async () => {
      const result = await get().refresh()
      if (result !== 'ok') {
        set(result === 'denied' ? ANONYMOUS : { ...ANONYMOUS, status: 'unavailable' })
      }
    },
  }
})

export function clearSession(): void {
  epoch += 1
  inflight = null
  useSessionStore.setState(ANONYMOUS)
  queryClient.clear()
}

export const useEmail = () => useSessionStore((s) => s.email)
export const useUserId = () => useSessionStore((s) => s.userId)
