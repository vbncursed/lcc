import { useRef, useState, type ReactNode } from 'react'

import type { ApiProblem } from '@/shared/api'

import { isRetryable, type User } from '@/entities/user'
import { ResetPasswordDialog, useToggleActive } from '@/features/user-actions'
import { UserListFilter, type UserFilterInput } from '@/features/user-list-filter'
import { PAGE_SIZE, cn, formatRecords } from '@/shared/lib'
import { Banner, Card, ListSkeleton, Pagination } from '@/shared/ui'

import type { RowActions } from './UserActions'

import { usePagedUsers } from '../model/use-paged-users'
import { useForbiddenRedirect, useIsSelf } from '../model/use-table-session'
import { UsersList } from './UsersList'

const SELF_OR_LAST_ADMIN = 'Нельзя отключить себя или последнего администратора.'
const RESET_DONE = 'Пароль обновлён. Все сессии пользователя завершены.'

function ToggleErrorBanner({ toggle }: { toggle: ReturnType<typeof useToggleActive> }) {
  const toggleError = toggle.error
  if (!toggleError) {
    return null
  }
  const text =
    toggleError.status === 409 && !toggle.variables.active
      ? SELF_OR_LAST_ADMIN
      : toggleError.message
  return (
    <Banner onRetry={isRetryable(toggleError) ? () => toggle.mutate(toggle.variables) : undefined}>
      {text}
    </Banner>
  )
}

function ListError({ error, onRetry }: { error: ApiProblem; onRetry: () => void }) {
  return <Banner onRetry={isRetryable(error) ? onRetry : undefined}>{error.message}</Banner>
}

function ResetDoneNote() {
  return (
    <output className="rounded-control border border-border p-3 text-sm leading-5 text-text">
      {RESET_DONE}
    </output>
  )
}

/** Fades the old page while the next one loads; quick answers never reach the dimmed state. */
function Dimmed({ busy, children }: { busy: boolean; children: ReactNode }) {
  return (
    <div
      aria-busy={busy}
      className={cn('transition-opacity duration-150 ease-out', busy && 'opacity-60 delay-200')}
    >
      {children}
    </div>
  )
}

type ResetState = { user: User; open: boolean } | null

// `open` is separate from the user only so the dialog can play its exit animation.
function useResetFlow() {
  const [reset, setReset] = useState<ResetState>(null)
  const [done, setDone] = useState(false)
  return {
    reset,
    done,
    start: (user: User) => setReset({ user, open: true }),
    close: (isDone: boolean) => {
      setReset((r) => r && { ...r, open: false })
      setDone(isDone)
    },
    dismissNote: () => setDone(false),
  }
}

type ResetFlow = ReturnType<typeof useResetFlow>

function ResetDialog({ flow }: { flow: ResetFlow }) {
  const { reset } = flow
  if (!reset) {
    return null
  }
  return (
    <ResetPasswordDialog
      key={reset.user.id}
      user={reset.user}
      open={reset.open}
      onClose={() => flow.close(false)}
      onDone={() => flow.close(true)}
    />
  )
}

type BodyProps = {
  list: ReturnType<typeof usePagedUsers>
  actions: RowActions
  onClearSearch: () => void
}

function UsersBody({ list, actions, onClearSearch }: BodyProps) {
  const { data, isPending, isPlaceholderData, query } = list
  if (isPending) {
    return <ListSkeleton label="Загружаем пользователей…" />
  }
  return (
    data && (
      <Dimmed busy={isPlaceholderData}>
        <UsersList
          rows={data.items}
          query={query}
          actions={actions}
          onClearSearch={onClearSearch}
        />
      </Dimmed>
    )
  )
}

export function UsersTable() {
  const [input, setInput] = useState<UserFilterInput>({ text: '', role: 'all' })
  const flow = useResetFlow()
  const cardRef = useRef<HTMLDivElement>(null)
  const list = usePagedUsers(input, cardRef)
  const { data, error, isPending, refetch, page, goTo } = list
  const toggle = useToggleActive()
  const isSelf = useIsSelf()
  const resetToggle = toggle.reset

  const clearNotices = () => {
    flow.dismissNote()
    resetToggle()
  }

  useForbiddenRedirect(error)

  const actions: RowActions = {
    isSelf,
    togglePendingId: toggle.isPending ? toggle.variables.id : undefined,
    onReset: (u: User) => {
      clearNotices()
      flow.start(u)
    },
    onToggle: (u: User) => toggle.mutate({ id: u.id, active: !u.active }),
  }

  return (
    <Card ref={cardRef} className="min-w-0 flex-[999_1_560px]">
      <Card.Head tone="deep" align="start" aside={data && formatRecords(data.total)}>
        Пользователи
      </Card.Head>
      <Card.Body className="flex flex-col gap-4">
        <UserListFilter
          value={input}
          onChange={(next) => {
            setInput(next)
            clearNotices()
          }}
        />
        {error && <ListError error={error} onRetry={() => void refetch()} />}
        <ToggleErrorBanner toggle={toggle} />
        {flow.done && <ResetDoneNote />}
        <UsersBody
          list={list}
          actions={actions}
          onClearSearch={() => setInput({ ...input, text: '' })}
        />
      </Card.Body>
      {(data || isPending) && (
        <Pagination page={page} pageSize={PAGE_SIZE} total={data?.total} onChange={goTo} />
      )}
      <ResetDialog flow={flow} />
    </Card>
  )
}
