import { useQuery } from '@tanstack/react-query'

import { downloadsSummary, rethrow, type ApiProblem } from '@/shared/api'

import { toSummary, type DownloadSummary } from '../model/types'

export function useDownloadSummary() {
  return useQuery<DownloadSummary, ApiProblem>({
    queryKey: ['downloads', 'summary'],
    queryFn: async ({ signal }) => {
      const { data } = await downloadsSummary({ signal, throwOnError: true }).catch(rethrow)
      return toSummary(data)
    },
    retry: false,
  })
}
