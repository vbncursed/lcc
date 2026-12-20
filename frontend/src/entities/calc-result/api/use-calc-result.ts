import { skipToken, useQuery } from '@tanstack/react-query'

import type { CalcResult } from '../model/types'

export const calcResultKey = ['calc-result'] as const

// The result is only ever written by the calculation mutation, so the query has no fetcher.
export function useCalcResult(): CalcResult | undefined {
  return useQuery<CalcResult>({
    queryKey: calcResultKey,
    queryFn: skipToken,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
  }).data
}
