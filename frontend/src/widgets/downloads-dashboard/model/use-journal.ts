import { useState, type RefObject } from 'react'
import { useSearchParams } from 'react-router'

import { useDownloads } from '@/entities/download'
import { searchQuery, useDebouncedValue } from '@/shared/lib'
import { scrollToStart } from '@/shared/ui'

const SEARCH_DELAY_MS = 300
export const USER_PARAM = 'user'

/** Journal rows for the `?user=` filter and the search box; a new filter returns to page one. */
export function useJournal(listRef: RefObject<HTMLElement | null>) {
  const [searchParams, setSearchParams] = useSearchParams()
  const userId = searchParams.get(USER_PARAM) ?? ''
  const [text, setText] = useState('')
  const [pageAt, setPageAt] = useState({ page: 1, filter: '' })
  const query = searchQuery(useDebouncedValue(text, SEARCH_DELAY_MS))
  const filter = `${userId}|${query}`
  const page = pageAt.filter === filter ? pageAt.page : 1
  const result = useDownloads({ userId, query, page })
  const clearUser = () =>
    setSearchParams((prev) => {
      const next = new URLSearchParams(prev)
      next.delete(USER_PARAM)
      return next
    })
  return {
    ...result,
    userId,
    text,
    query,
    page,
    setText,
    clearUser,
    goTo: (next: number) => {
      setPageAt({ page: next, filter })
      scrollToStart(listRef.current)
    },
  }
}
