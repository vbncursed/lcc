import { useMutation } from '@tanstack/react-query'

import type { Payload } from '@/entities/form-schema'

import { calcResultKey, type CalcResult } from '@/entities/calc-result'
import { useSessionStore } from '@/entities/session'
import { calculate, queryClient, toApiProblem, type ApiProblem } from '@/shared/api'

// `owner` is the user the request was made for, so a late answer cannot leak into another session.
export type CalcOutcome = { owner: string | null; result: CalcResult } | { problem: ApiProblem }

export function useCalculate() {
  return useMutation({
    mutationFn: async (params: Payload): Promise<CalcOutcome> => {
      const owner = useSessionStore.getState().email
      const { data, error } = await calculate({ body: { params } })
      return data ? { owner, result: data } : { problem: toApiProblem(error) }
    },
  })
}

// Called from the per-call callback only: reset() and unmount drop that callback.
export function storeResult(outcome: CalcOutcome): void {
  if ('result' in outcome && outcome.owner === useSessionStore.getState().email) {
    queryClient.setQueryData(calcResultKey, outcome.result)
  }
}
