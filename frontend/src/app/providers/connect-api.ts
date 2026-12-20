import { clearSession, useSessionStore } from '@/entities/session'
import { configureApi } from '@/shared/api'

export function connectApi(baseUrl: string = import.meta.env.VITE_API_URL ?? ''): void {
  configureApi({
    baseUrl,
    getAccessToken: () => useSessionStore.getState().accessToken,
    refresh: () => useSessionStore.getState().refresh(),
    // Guards redirect to /login once the status turns anonymous.
    onAuthLost: clearSession,
  })
}
