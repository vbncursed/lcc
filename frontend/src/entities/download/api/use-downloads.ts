import { keepPreviousData, useQuery } from '@tanstack/react-query'

import { listDownloads, rethrow, type ApiProblem } from '@/shared/api'
import { PAGE_SIZE, searchQuery } from '@/shared/lib'

import { toDownload, type DownloadsFilter, type DownloadsPage } from '../model/types'

/** `query` shorter than the search minimum is treated as no search. */
export function useDownloads({ userId, query, page }: DownloadsFilter) {
  const q = searchQuery(query)
  return useQuery<DownloadsPage, ApiProblem>({
    queryKey: ['downloads', 'list', userId, q, page],
    queryFn: async ({ signal }) => {
      const { data } = await listDownloads({
        query: {
          user_id: userId || undefined,
          query: q || undefined,
          limit: PAGE_SIZE,
          offset: (page - 1) * PAGE_SIZE,
        },
        signal,
        throwOnError: true,
      }).catch(rethrow)
      return { items: data.items.map(toDownload), total: data.total }
    },
    placeholderData: keepPreviousData,
    retry: false,
  })
}
