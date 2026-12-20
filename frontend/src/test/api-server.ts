import { setupServer } from 'msw/node'
import { afterAll, beforeAll } from 'vitest'

import { configureApi } from '@/shared/api'

export const BASE = 'http://api.test'

// One MSW server per test file; the API client is anonymous and never refreshes.
export function startApiServer() {
  const server = setupServer()
  beforeAll(() => {
    server.listen()
    configureApi({
      baseUrl: BASE,
      getAccessToken: () => null,
      refresh: async () => 'denied',
      onAuthLost: () => {},
    })
  })
  afterAll(() => server.close())
  return server
}
