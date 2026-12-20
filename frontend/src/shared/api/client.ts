import { toApiProblem } from './errors'
import { client } from './generated/client.gen'

// 'denied' is a definitive 401/403 from the refresh endpoint; 'unavailable' is anything transient.
export type RefreshResult = 'ok' | 'denied' | 'unavailable'

export type ApiConfig = {
  baseUrl: string
  getAccessToken: () => string | null
  refresh: () => Promise<RefreshResult>
  onAuthLost: () => void
}

const AUTH_PATHS = ['/auth/login', '/auth/refresh', '/auth/logout']

client.interceptors.error.use((error, response) =>
  toApiProblem(error, response?.status ?? 0, response?.headers.get('Retry-After')),
)

const withToken = (request: Request, token: string | null) => {
  if (token) {
    request.headers.set('Authorization', `Bearer ${token}`)
  }
  return request
}

export function configureApi({ baseUrl, getAccessToken, refresh, onAuthLost }: ApiConfig): void {
  client.setConfig({
    baseUrl,
    credentials: 'same-origin',
    fetch: async (input, init) => {
      const request = new Request(input, init)
      const retry = request.clone()
      const sent = getAccessToken()
      const response = await globalThis.fetch(withToken(request, sent))
      if (
        response.status !== 401 ||
        AUTH_PATHS.some((p) => new URL(request.url).pathname.endsWith(p))
      ) {
        return response
      }
      // Someone else already replaced the token this request failed with: just retry.
      if (getAccessToken() === sent) {
        const result = await refresh()
        if (result === 'denied') {
          onAuthLost()
          return response
        }
        if (result === 'unavailable') {
          // The generated client turns a thrown fetch error into a network problem.
          throw new TypeError('Session refresh unavailable')
        }
      }
      return globalThis.fetch(withToken(retry, getAccessToken()))
    },
  })
}
