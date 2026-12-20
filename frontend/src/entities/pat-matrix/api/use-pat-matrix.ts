import { useQuery } from '@tanstack/react-query'

import { CATALOG_STALE_MS, patMatrix, rethrow, type ApiProblem, type MatrixDto } from '@/shared/api'

export function usePatMatrix() {
  return useQuery<MatrixDto, ApiProblem>({
    queryKey: ['pat-matrix'],
    queryFn: async () => {
      const { data } = await patMatrix({ throwOnError: true }).catch(rethrow)
      return data
    },
    staleTime: CATALOG_STALE_MS,
    // 422 is a stable answer ("not loaded"); other failures are retried by the user.
    retry: false,
  })
}
