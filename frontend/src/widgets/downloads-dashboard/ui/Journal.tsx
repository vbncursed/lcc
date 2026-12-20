import { useRef, type ComponentProps } from 'react'

import type { Download } from '@/entities/download'

import { isRetryable } from '@/entities/user'
import { PAGE_SIZE, cn, formatRecords, missingChars, searchHint } from '@/shared/lib'
import { Banner, Button, Card, Email, ListSkeleton, Pagination, TextField } from '@/shared/ui'

import { useJournal } from '../model/use-journal'
import { useJournalSchemas } from '../model/use-journal-schemas'
import { JournalRows } from './JournalRows'

type EmptyProps = {
  query: string
  /** Who the journal is filtered to; undefined when it shows everyone. */
  user?: string
  onClearSearch: () => void
  onClearUser: () => void
}

function Empty({ query, user, onClearSearch, onClearUser }: EmptyProps) {
  if (query || user) {
    return (
      <div className="flex flex-col items-center gap-2 py-2 text-center">
        <strong className="wrap-anywhere">
          {query ? `Выгрузок по запросу «${query}» нет` : `У ${user} нет выгрузок`}
        </strong>
        <Button size="touch" onClick={query ? onClearSearch : onClearUser}>
          {query ? 'Сбросить поиск' : 'Сбросить фильтр'}
        </Button>
      </div>
    )
  }
  return (
    <div className="flex flex-col items-center gap-2 py-4 text-center">
      <strong>Пока никто ничего не скачал</strong>
      <span className="text-sm text-muted">
        Когда пользователи начнут выгружать расчёты в Excel, они появятся здесь.
      </span>
    </div>
  )
}

function UserChip({ label, onClear }: { label: string; onClear: () => void }) {
  return (
    <div className="flex min-w-0 items-center gap-2 rounded-control border border-border px-3">
      <span className="min-w-0 text-sm">
        Пользователь: <Email value={label} />
      </span>
      <Button
        variant="link"
        aria-label="Сбросить фильтр по пользователю"
        className="flex-none no-underline"
        onClick={onClear}
      >
        ×
      </Button>
    </div>
  )
}

type JournalState = ReturnType<typeof useJournal>

function JournalFilter({ j, label }: { j: JournalState; label: string }) {
  return (
    <div className="flex flex-wrap items-start gap-3">
      <div className="min-w-0 flex-[1_1_280px]">
        <TextField
          label="Поиск по почте"
          type="search"
          hideLabel
          placeholder="Поиск по почте"
          autoComplete="off"
          hintRole={missingChars(j.text) > 0 ? 'status' : undefined}
          hint={searchHint(j.text, 'выгрузок')}
          value={j.text}
          onChange={(e) => j.setText(e.target.value)}
        />
      </div>
      {j.userId && <UserChip label={label} onClear={j.clearUser} />}
    </div>
  )
}

function JournalNotices({ j, label }: { j: JournalState; label: string }) {
  return (
    <>
      {j.error && (
        <Banner onRetry={isRetryable(j.error) ? () => void j.refetch() : undefined}>
          {j.error.message}
        </Banner>
      )}
      {j.isPending && <ListSkeleton label="Загружаем журнал…" />}
      {j.data?.items.length === 0 && (
        <Empty
          query={j.query}
          user={j.userId ? label : undefined}
          onClearSearch={() => j.setText('')}
          onClearUser={j.clearUser}
        />
      )}
    </>
  )
}

// Every row answers the same user filter, so the first row names the user; rows kept from the
// previous query (placeholder data) answer another filter and must not name this one.
const filterLabel = (j: JournalState, rows: Download[]) =>
  (!j.isPlaceholderData && rows[0]?.userEmail) || j.userId

type PageProps = {
  j: JournalState
  rows: Download[]
  fields: ComponentProps<typeof JournalRows>['fields']
}

function JournalPage({ j, rows, fields }: PageProps) {
  return (
    <div
      aria-busy={j.isPlaceholderData}
      className={cn(
        'px-4 pb-4 transition-opacity duration-150 ease-out md:p-0',
        j.isPlaceholderData && 'opacity-60 delay-200',
      )}
    >
      <JournalRows rows={rows} fields={fields} />
    </div>
  )
}

function JournalPager({ j }: { j: JournalState }) {
  if (!j.data && !j.isPending) {
    return null
  }
  return <Pagination page={j.page} pageSize={PAGE_SIZE} total={j.data?.total} onChange={j.goTo} />
}

export function Journal() {
  const cardRef = useRef<HTMLDivElement>(null)
  const j = useJournal(cardRef)
  const rows = j.data?.items ?? []
  const fields = useJournalSchemas(rows)
  const label = filterLabel(j, rows)
  return (
    <Card ref={cardRef}>
      <Card.Head tone="deep" align="start" aside={j.data && formatRecords(j.data.total)}>
        Журнал выгрузок
      </Card.Head>
      <Card.Body className="flex flex-col gap-3">
        <JournalFilter j={j} label={label} />
        <JournalNotices j={j} label={label} />
      </Card.Body>
      {rows.length > 0 && <JournalPage j={j} rows={rows} fields={fields} />}
      <JournalPager j={j} />
    </Card>
  )
}
