import { useState, type RefObject } from 'react'

import type { UserFilterInput } from '@/features/user-list-filter'

import { useUsers } from '@/entities/user'
import { searchQuery, useDebouncedValue } from '@/shared/lib'
import { scrollToStart } from '@/shared/ui'

const SEARCH_DELAY_MS = 300

/** Users for the filter inputs; a new search or role falls back to the first page. */
export function usePagedUsers(input: UserFilterInput, listRef: RefObject<HTMLElement | null>) {
  const [pageAt, setPageAt] = useState({ page: 1, filter: '' })
  const query = searchQuery(useDebouncedValue(input.text, SEARCH_DELAY_MS))
  const filter = `${query}|${input.role}`
  const page = pageAt.filter === filter ? pageAt.page : 1
  const result = useUsers({ query, role: input.role, page })
  const goTo = (next: number) => {
    setPageAt({ page: next, filter })
    scrollToStart(listRef.current)
  }
  return { ...result, query, page, goTo }
}
