import { renderHook, waitFor } from '@testing-library/react'
import { http, HttpResponse } from 'msw'
import { afterEach, describe, expect, it } from 'vitest'

import { UNAVAILABLE_MESSAGE } from '@/shared/api'
import { BASE, startApiServer } from '@/test/api-server'
import { queryWrapper } from '@/test/query-wrapper'

import { useExportExcel } from './use-export-excel'

const server = startApiServer()

afterEach(() => server.resetHandlers())

describe('useExportExcel', () => {
  it('turns a network error into the unavailable banner', async () => {
    server.use(http.post(`${BASE}/api/v1/export`, () => HttpResponse.error()))
    const { result } = renderHook(() => useExportExcel(), { wrapper: queryWrapper })
    result.current.mutate({})
    await waitFor(() => {
      expect(result.current.data).toBe(UNAVAILABLE_MESSAGE)
    })
  })

  it.each([400, 422])('preserves a field error from status %i', async (status) => {
    server.use(
      http.post(`${BASE}/api/v1/export`, () =>
        HttpResponse.json({ code: 'invalid_argument', details: { field: 'p113' } }, { status }),
      ),
    )
    const { result } = renderHook(() => useExportExcel(), { wrapper: queryWrapper })
    result.current.mutate({})
    await waitFor(() => {
      expect(result.current.data).toEqual({
        status,
        code: 'invalid_argument',
        message: 'Проверьте введённые данные',
        field: 'p113',
      })
    })
  })
})
