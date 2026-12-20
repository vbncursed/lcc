import { ROLE_LABEL, type User } from '@/entities/user'
import { formatDate, useIsPhone } from '@/shared/lib'
import { Button, DataTable, Email } from '@/shared/ui'

import { UserActions, type RowActions } from './UserActions'
import { UserCards } from './UserCards'
import { DownloadsCount, UserStatus } from './UserStatus'

type Props = {
  rows: User[]
  /** The search the rows answer; empty when nothing is searched. */
  query: string
  actions: RowActions
  onClearSearch: () => void
}

function NothingFound({ query, onClear }: { query: string; onClear: () => void }) {
  return (
    <div className="flex flex-col items-center gap-2 py-4 text-center">
      <strong className="wrap-anywhere">Никого не нашли по запросу «{query}»</strong>
      <span className="text-sm text-muted">Проверьте почту: поиск идёт по всем пользователям.</span>
      <Button size="touch" onClick={onClear}>
        Сбросить поиск
      </Button>
    </div>
  )
}

function UsersGrid({ rows, actions }: { rows: User[]; actions: RowActions }) {
  return (
    <DataTable
      caption="Список пользователей"
      emptyText="Нет пользователей"
      rows={rows}
      rowKey={(u) => u.id}
      columns={[
        {
          key: 'email',
          header: 'Почта',
          render: (u) => <Email value={u.email} />,
        },
        { key: 'role', header: 'Роль', render: (u) => ROLE_LABEL[u.role] },
        { key: 'createdAt', header: 'Создан', render: (u) => formatDate(u.createdAt) },
        { key: 'active', header: 'Статус', render: (u) => <UserStatus active={u.active} /> },
        {
          key: 'downloadsCount',
          header: 'Скачиваний',
          render: (u) => <DownloadsCount user={u} />,
        },
        {
          key: 'id',
          header: 'Действия',
          render: (u) => (
            <UserActions
              user={u}
              isSelf={actions.isSelf(u)}
              togglePending={actions.togglePendingId === u.id}
              onReset={() => actions.onReset(u)}
              onToggle={() => actions.onToggle(u)}
            />
          ),
        },
      ]}
    />
  )
}

export function UsersList({ rows, query, actions, onClearSearch }: Props) {
  const phone = useIsPhone()
  if (rows.length === 0 && query) {
    return <NothingFound query={query} onClear={onClearSearch} />
  }
  return (
    <>
      {phone && rows.length > 0 ? (
        <UserCards rows={rows} actions={actions} />
      ) : (
        <UsersGrid rows={rows} actions={actions} />
      )}
      {rows.some((u) => u.downloadsCount === null) && (
        <p className="text-xs leading-4 text-muted">
          Счётчики скачиваний временно недоступны, остальные данные в порядке.
        </p>
      )}
    </>
  )
}
