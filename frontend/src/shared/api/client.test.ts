import { http, HttpResponse } from 'msw'
import { setupServer } from 'msw/node'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'

import { configureApi } from './client'
import { toApiProblem, type ApiProblem } from './errors'
import { list, login, logout, refresh } from './generated'

const BASE = 'http://api.test'
const server = setupServer()

beforeAll(() => server.listen())
afterEach(() => server.resetHandlers())
afterAll(() => server.close())

let token: string | null
const refreshFn = vi.fn<() => Promise<'ok' | 'denied' | 'unavailable'>>()
const onAuthLost = vi.fn<() => void>()

beforeEach(() => {
  token = 'old'
  refreshFn.mockReset()
  onAuthLost.mockReset()
  configureApi({ baseUrl: BASE, getAccessToken: () => token, refresh: refreshFn, onAuthLost })
})

const seenAuth: Array<string | null> = []
const guarded = http.get(`${BASE}/api/v1/assessments`, ({ request }) => {
  const auth = request.headers.get('Authorization')
  seenAuth.push(auth)
  return auth === 'Bearer new' || auth === 'Bearer old'
    ? HttpResponse.json([])
    : HttpResponse.json({ code: 'unauthorized', message: 'x' }, { status: 401 })
})

const deny = () => HttpResponse.json({ code: 'unauthorized', message: '' }, { status: 401 })
const body = (code: string, details?: unknown) => ({ code, message: 'en', details })

describe('configureApi', () => {
  beforeEach(() => {
    seenAuth.length = 0
  })

  it('adds the bearer token', async () => {
    server.use(guarded)
    const res = await list()
    expect(res.error).toBeUndefined()
    expect(seenAuth).toEqual(['Bearer old'])
  })

  it('refreshes once on 401 and retries with the new token', async () => {
    server.use(guarded)
    token = 'stale'
    refreshFn.mockImplementation(async () => {
      token = 'new'
      return 'ok'
    })
    const res = await list()
    expect(res.error).toBeUndefined()
    expect(refreshFn).toHaveBeenCalledTimes(1)
    expect(seenAuth).toEqual(['Bearer stale', 'Bearer new'])
  })

  it('retries without refreshing when the token was already replaced', async () => {
    seenAuth.length = 0
    server.use(
      http.get(`${BASE}/api/v1/assessments`, ({ request }) => {
        const auth = request.headers.get('Authorization')
        seenAuth.push(auth)
        if (auth === 'Bearer stale') {
          token = 'new' // another request finished a refresh while this one was in flight
          return HttpResponse.json({ code: 'unauthorized', message: '' }, { status: 401 })
        }
        return HttpResponse.json([])
      }),
    )
    token = 'stale'
    const res = await list()
    expect(res.error).toBeUndefined()
    expect(refreshFn).not.toHaveBeenCalled()
    expect(seenAuth).toEqual(['Bearer stale', 'Bearer new'])
  })

  it('keeps the session and reports a network problem when refresh is unavailable', async () => {
    server.use(guarded)
    token = 'stale'
    refreshFn.mockResolvedValue('unavailable')
    const res = await list()
    expect(onAuthLost).not.toHaveBeenCalled()
    expect(res.error).toMatchObject({ status: 0, code: 'network' })
  })

  it('calls onAuthLost and returns a 401 problem when refresh fails', async () => {
    server.use(guarded)
    token = 'stale'
    refreshFn.mockResolvedValue('denied')
    const res = await list()
    expect(onAuthLost).toHaveBeenCalledTimes(1)
    expect(res.error).toMatchObject({ status: 401, code: 'unauthorized' })
  })

  it('does not retry a request that is still 401 after refresh', async () => {
    server.use(
      http.get(`${BASE}/api/v1/assessments`, () =>
        HttpResponse.json({ code: 'unauthorized', message: '' }, { status: 401 }),
      ),
    )
    refreshFn.mockResolvedValue('ok')
    const res = await list()
    expect(refreshFn).toHaveBeenCalledTimes(1)
    expect(res.error).toMatchObject({ status: 401 })
  })

  it('never refreshes on 401 from login or refresh', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/login`, deny),
      http.post(`${BASE}/api/v1/auth/refresh`, deny),
    )
    const a = await login({ body: { email: 'a@b.c', password: 'p' } })
    const b = await refresh()
    expect(refreshFn).not.toHaveBeenCalled()
    expect(onAuthLost).not.toHaveBeenCalled()
    expect([a.error, b.error]).toEqual([
      expect.objectContaining({ status: 401 }),
      expect.objectContaining({ status: 401 }),
    ])
  })

  it('never refreshes on 401 from logout', async () => {
    server.use(http.post(`${BASE}/api/v1/auth/logout`, deny))
    const res = await logout()
    expect(refreshFn).not.toHaveBeenCalled()
    expect(onAuthLost).not.toHaveBeenCalled()
    expect(res.error).toMatchObject({ status: 401 })
  })

  it('sends the refresh cookie with same-origin credentials', async () => {
    let credentials = ''
    server.use(
      http.post(`${BASE}/api/v1/auth/refresh`, ({ request }) => {
        credentials = request.credentials
        return HttpResponse.json({ access_token: 't', access_expires_at: '2026-01-01T00:00:00Z' })
      }),
    )
    await refresh()
    expect(credentials).toBe('same-origin')
  })

  it('maps a network failure to code network', async () => {
    server.use(http.get(`${BASE}/api/v1/assessments`, () => HttpResponse.error()))
    const res = await list()
    expect(res.error).toMatchObject({ status: 0, code: 'network' })
  })

  it.each([
    ['61', 'Слишком много попыток. Повторите через 2 мин.', 61],
    ['30', 'Слишком много попыток. Повторите через 1 мин.', 30],
    ['0', 'Слишком много попыток. Повторите через 1 мин.', 0],
    [null, 'Слишком много попыток. Повторите позже.', undefined],
    ['Wed, 21 Oct 2026 07:28:00 GMT', 'Слишком много попыток. Повторите позже.', undefined],
  ])('reads Retry-After %s from a 429 response', async (header, message, retryAfterSecs) => {
    server.use(
      http.post(`${BASE}/api/v1/auth/login`, () =>
        HttpResponse.json(body('rate_limited'), {
          status: 429,
          headers: header === null ? {} : { 'Retry-After': header },
        }),
      ),
    )
    const res = await login({ body: { email: 'a@b.co', password: 'p' } })
    expect(res.error).toEqual({ status: 429, code: 'rate_limited', message, retryAfterSecs })
  })

  it('maps a 429 without our body (nginx) to rate_limited', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/login`, () =>
        HttpResponse.text('<html>', { status: 429, headers: { 'Retry-After': '120' } }),
      ),
    )
    const res = await login({ body: { email: 'a@b.co', password: 'p' } })
    expect(res.error).toMatchObject({ status: 429, code: 'rate_limited', retryAfterSecs: 120 })
  })

  it('maps gateway errors with field to a Russian ApiProblem', async () => {
    server.use(
      http.get(`${BASE}/api/v1/assessments`, () =>
        HttpResponse.json(
          { code: 'invalid_argument', message: 'bad', details: { field: 'p16' } },
          { status: 400 },
        ),
      ),
    )
    const res = await list()
    expect(res.error).toEqual({
      status: 400,
      code: 'invalid_argument',
      message: expect.stringMatching(/[а-я]/),
      field: 'p16',
    })
  })
})

describe('toApiProblem', () => {
  it.each([
    ['invalid_argument'],
    ['read_only'],
    ['unauthorized'],
    ['forbidden'],
    ['not_found'],
    ['conflict'],
    ['payload_too_large'],
    ['unavailable'],
  ])('has a Russian message for %s', (code) => {
    expect(toApiProblem(body(code), 400).message).toMatch(/^[А-Я]/)
  })

  it('uses the generic text for failed_precondition', () => {
    expect(toApiProblem(body('failed_precondition'), 422).message).toBe(
      'Расчёт невозможен для этих данных',
    )
  })

  it('keeps details.field', () => {
    expect(toApiProblem(body('invalid_argument', { field: 'p3' }), 400).field).toBe('p3')
  })

  it('treats a thrown TypeError as network', () => {
    expect(toApiProblem(new TypeError('Failed to fetch'))).toMatchObject({
      status: 0,
      code: 'network',
    })
  })

  it('derives the code from status for non-JSON errors', () => {
    expect(toApiProblem('<html>', 503)).toMatchObject({ status: 503, code: 'unavailable' })
  })

  it.each([[500], [502], [503], [504]])(
    'maps %s to unavailable even with another body code',
    (status) => {
      expect(toApiProblem(body('internal'), status)).toMatchObject({ status, code: 'unavailable' })
    },
  )

  it('passes an existing ApiProblem through', () => {
    const p: ApiProblem = { status: 409, code: 'conflict', message: 'm' }
    expect(toApiProblem(p)).toBe(p)
  })
})
