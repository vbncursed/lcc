import { renderHook, waitFor } from '@testing-library/react'
import { http, HttpResponse } from 'msw'
import { afterEach, describe, expect, it } from 'vitest'

import { UNAVAILABLE_MESSAGE } from '@/shared/api'
import { BASE, startApiServer } from '@/test/api-server'
import { queryWrapper } from '@/test/query-wrapper'

import { useCalculate } from './use-calculate'

const server = startApiServer()

afterEach(() => server.resetHandlers())

describe('useCalculate', () => {
  it('turns a network error into an unavailable problem', async () => {
    server.use(http.post(`${BASE}/api/v1/calc`, () => HttpResponse.error()))
    const { result } = renderHook(() => useCalculate(), { wrapper: queryWrapper })
    result.current.mutate({})
    await waitFor(() => {
      expect(result.current.data).toMatchObject({ problem: { message: UNAVAILABLE_MESSAGE } })
    })
  })
})
