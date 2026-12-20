import type { ReactNode } from 'react'

import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { renderHook, waitFor } from '@testing-library/react'
import { http, HttpResponse } from 'msw'
import { afterEach, describe, expect, it } from 'vitest'

import { useSessionStore } from '@/entities/session'
import { BASE, startApiServer } from '@/test/api-server'

import { useLogin } from './use-login'

const server = startApiServer()

afterEach(() => server.resetHandlers())

describe('useLogin', () => {
  it('reports a problem when the server returns a token that cannot be read', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/login`, () =>
        HttpResponse.json({ access_token: 'garbage', access_expires_at: '2030-01-01T00:00:00Z' }),
      ),
    )
    const client = new QueryClient()
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    )
    const { result } = renderHook(() => useLogin(), { wrapper })
    result.current.mutate({ email: 'a@b.co', password: 'p' })
    await waitFor(() => {
      expect(result.current.data).toMatchObject({ status: 502, code: 'unavailable' })
    })
    expect(useSessionStore.getState().status).not.toBe('authenticated')
  })

  it('returns the rate limit problem with the wait time', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/login`, () =>
        HttpResponse.json(
          { code: 'rate_limited', message: 'x' },
          { status: 429, headers: { 'Retry-After': '300' } },
        ),
      ),
    )
    const client = new QueryClient()
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    )
    const { result } = renderHook(() => useLogin(), { wrapper })
    result.current.mutate({ email: 'a@b.co', password: 'p' })
    await waitFor(() => {
      expect(result.current.data).toMatchObject({ status: 429, retryAfterSecs: 300 })
    })
  })
})
