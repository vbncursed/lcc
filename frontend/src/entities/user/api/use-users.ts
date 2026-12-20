import { keepPreviousData, useQuery } from '@tanstack/react-query'

import { listUsers, queryClient, rethrow, type ApiProblem } from '@/shared/api'
import { PAGE_SIZE, searchQuery } from '@/shared/lib'

import type { UserFilter, UsersPage } from '../model/types'

import { toUser } from '../model/types'

const usersKey = ['users'] as const

export const invalidateUsers = () => queryClient.invalidateQueries({ queryKey: usersKey })

type UsersRequest = UserFilter & { page: number }

export function useUsers({ query, role, page }: UsersRequest) {
  const q = searchQuery(query)
  return useQuery<UsersPage, ApiProblem>({
    queryKey: [...usersKey, q, role, page],
    queryFn: async ({ signal }) => {
      const { data } = await listUsers({
        query: {
          query: q || undefined,
          role: role === 'all' ? undefined : role,
          limit: PAGE_SIZE,
          offset: (page - 1) * PAGE_SIZE,
        },
        signal,
        throwOnError: true,
      }).catch(rethrow)
      return { items: data.items.map(toUser), total: data.total }
    },
    placeholderData: keepPreviousData,
    retry: false,
  })
}
