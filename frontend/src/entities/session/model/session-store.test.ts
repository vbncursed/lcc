import { delay, http, HttpResponse } from 'msw'
import { setupServer } from 'msw/node'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'

import { configureApi, list, queryClient } from '@/shared/api'

import { clearSession, useSessionStore } from './session-store'

const BASE = 'http://api.test'
const server = setupServer()

const b64url = (value: object) =>
  btoa(JSON.stringify(value)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '')
const jwt = (role?: string, email?: string) =>
  `${b64url({ alg: 'none' })}.${b64url({ sub: '1', role, email })}.sig`
const pair = (role?: string, email?: string) => ({
  access_token: jwt(role, email),
  access_expires_at: '2030-01-01T00:00:00Z',
})

beforeAll(() => server.listen())
afterAll(() => server.close())
beforeEach(() => {
  useSessionStore.setState(useSessionStore.getInitialState())
  queryClient.clear()
  configureApi({
    baseUrl: BASE,
    getAccessToken: () => useSessionStore.getState().accessToken,
    refresh: () => useSessionStore.getState().refresh(),
    onAuthLost: clearSession,
  })
})
afterEach(() => server.resetHandlers())

const state = () => useSessionStore.getState()

describe('signIn', () => {
  it('authenticates with the role from the token', () => {
    state().signIn(jwt('admin'))
    expect(state()).toMatchObject({ status: 'authenticated', role: 'admin' })
  })

  it('defaults the role to user', () => {
    state().signIn(jwt())
    expect(state()).toMatchObject({ status: 'authenticated', role: 'user' })
  })

  it('keeps the user id from sub and clears it with the session', () => {
    state().signIn(jwt('admin'))
    expect(state().userId).toBe('1')
    clearSession()
    expect(state().userId).toBeNull()
  })

  it('stays anonymous for a garbage token', () => {
    state().signIn('garbage')
    expect(state()).toMatchObject({ status: 'anonymous', accessToken: null })
  })
})

describe('email', () => {
  it('is read from the token and cleared on sign out', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/logout`, () => new HttpResponse(null, { status: 204 })),
    )
    state().signIn(jwt('user', 'a@b.co'))
    expect(state().email).toBe('a@b.co')
    await state().signOut()
    expect(state().email).toBeNull()
  })

  it('is null when the token has no email claim', () => {
    state().signIn(jwt('user'))
    expect(state().email).toBeNull()
  })

  it('is updated by a refresh', async () => {
    state().signIn(jwt('user', 'old@b.co'))
    server.use(
      http.post(`${BASE}/api/v1/auth/refresh`, () => HttpResponse.json(pair('user', 'new@b.co'))),
    )
    await state().refresh()
    expect(state().email).toBe('new@b.co')
  })

  it('restore sets it', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/refresh`, () => HttpResponse.json(pair('user', 'r@b.co'))),
    )
    await state().restore()
    expect(state().email).toBe('r@b.co')
  })
})

describe('restore', () => {
  it('authenticates when the refresh cookie is valid', async () => {
    server.use(http.post(`${BASE}/api/v1/auth/refresh`, () => HttpResponse.json(pair('admin'))))
    expect(state().status).toBe('restoring')
    await state().restore()
    expect(state()).toMatchObject({ status: 'authenticated', role: 'admin' })
  })

  it('becomes anonymous on 401', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/refresh`, () =>
        HttpResponse.json({ code: 'unauthorized', message: '' }, { status: 401 }),
      ),
    )
    await state().restore()
    expect(state()).toMatchObject({ status: 'anonymous', accessToken: null })
  })

  // Deliberate change: a network error used to mean anonymous; now it is a retryable state.
  it('becomes unavailable, not anonymous, when the network is down', async () => {
    server.use(http.post(`${BASE}/api/v1/auth/refresh`, () => HttpResponse.error()))
    await state().restore()
    expect(state().status).toBe('unavailable')
  })

  it('becomes unavailable on 503 and recovers on retry', async () => {
    let up = false
    server.use(
      http.post(`${BASE}/api/v1/auth/refresh`, () =>
        up
          ? HttpResponse.json(pair())
          : HttpResponse.json({ code: 'unavailable', message: '' }, { status: 503 }),
      ),
    )
    await state().restore()
    expect(state().status).toBe('unavailable')
    up = true
    await state().restore()
    expect(state().status).toBe('authenticated')
  })
})

describe('refresh', () => {
  it('shares one request between parallel calls', async () => {
    let calls = 0
    server.use(
      http.post(`${BASE}/api/v1/auth/refresh`, () => {
        calls += 1
        return HttpResponse.json(pair())
      }),
    )
    const results = await Promise.all([state().refresh(), state().refresh(), state().refresh()])
    expect(results).toEqual(['ok', 'ok', 'ok'])
    expect(calls).toBe(1)
  })
})

const protectedRoute = (valid: { token: string }) =>
  http.get(`${BASE}/api/v1/assessments`, ({ request }) =>
    request.headers.get('Authorization') === `Bearer ${valid.token}`
      ? HttpResponse.json([])
      : HttpResponse.json({ code: 'unauthorized', message: '' }, { status: 401 }),
  )

describe('logout during refresh', () => {
  it('drops a refresh that resolves after sign out', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/refresh`, async () => {
        await delay(150)
        return HttpResponse.json(pair('admin', 'a@b.co'))
      }),
      http.post(`${BASE}/api/v1/auth/logout`, () => new HttpResponse(null, { status: 204 })),
    )
    state().signIn(jwt('user'))
    const pending = state().refresh()
    await state().signOut()
    expect(await pending).toBe('denied')
    expect(state()).toMatchObject({ status: 'anonymous', accessToken: null, email: null })
  })
})

describe('signOut', () => {
  it('calls logout, then clears the session and the query cache', async () => {
    const live = { token: jwt('user') }
    let logoutAuth: string | null = null
    server.use(
      protectedRoute(live),
      http.post(`${BASE}/api/v1/auth/logout`, ({ request }) => {
        logoutAuth = request.headers.get('Authorization')
        live.token = 'revoked'
        return new HttpResponse(null, { status: 204 })
      }),
      http.post(`${BASE}/api/v1/auth/refresh`, () =>
        HttpResponse.json({ code: 'unauthorized', message: '' }, { status: 401 }),
      ),
    )
    state().signIn(live.token)
    const oldToken = live.token
    queryClient.setQueryData(['x'], 1)

    await state().signOut()

    expect(logoutAuth).toBe(`Bearer ${oldToken}`)
    expect(state()).toMatchObject({ status: 'anonymous', accessToken: null })
    expect(queryClient.getQueryCache().getAll()).toHaveLength(0)

    const res = await list({ headers: { Authorization: `Bearer ${oldToken}` } })
    expect(res.error).toMatchObject({ status: 401 })
  })

  it('still clears local data when the logout request fails', async () => {
    server.use(http.post(`${BASE}/api/v1/auth/logout`, () => HttpResponse.error()))
    state().signIn(jwt('user'))
    queryClient.setQueryData(['x'], 1)
    await state().signOut()
    expect(state()).toMatchObject({ status: 'anonymous', accessToken: null })
    expect(queryClient.getQueryCache().getAll()).toHaveLength(0)
  })
})

describe('401 handling through the store', () => {
  const stale = jwt('user', 'a@b.co')

  it('sends one refresh for parallel 401s', async () => {
    const live = { token: jwt('user', 'fresh@b.co') }
    let calls = 0
    server.use(
      protectedRoute(live),
      http.post(`${BASE}/api/v1/auth/refresh`, async () => {
        calls += 1
        await delay(20)
        return HttpResponse.json({
          access_token: live.token,
          access_expires_at: '2030-01-01T00:00:00Z',
        })
      }),
    )
    state().signIn(stale)
    const results = await Promise.all(Array.from({ length: 4 }, () => list()))
    expect(results.every((r) => r.error === undefined)).toBe(true)
    expect(calls).toBe(1)
  })

  it('keeps the session and the cache when refresh answers 503', async () => {
    server.use(
      protectedRoute({ token: 'never' }),
      http.post(`${BASE}/api/v1/auth/refresh`, () =>
        HttpResponse.json({ code: 'unavailable', message: '' }, { status: 503 }),
      ),
    )
    state().signIn(stale)
    queryClient.setQueryData(['x'], 1)
    const res = await list()
    expect(res.error).toMatchObject({ status: 0, code: 'network' })
    expect(state()).toMatchObject({ status: 'authenticated', accessToken: stale })
    expect(queryClient.getQueryData(['x'])).toBe(1)
  })

  it('signs out when refresh answers 401', async () => {
    server.use(
      protectedRoute({ token: 'never' }),
      http.post(`${BASE}/api/v1/auth/refresh`, () =>
        HttpResponse.json({ code: 'unauthorized', message: '' }, { status: 401 }),
      ),
    )
    state().signIn(stale)
    queryClient.setQueryData(['x'], 1)
    await list()
    expect(state().status).toBe('anonymous')
    expect(queryClient.getQueryData(['x'])).toBeUndefined()
  })
})
