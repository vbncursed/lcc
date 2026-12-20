import { ROLE_LABEL, type User } from '@/entities/user'
import { formatDate } from '@/shared/lib'
import { Email } from '@/shared/ui'

import { UserActions, type RowActions } from './UserActions'
import { DownloadsCount, UserStatus } from './UserStatus'

export function UserCards({ rows, actions }: { rows: User[]; actions: RowActions }) {
  return (
    <ul className="flex flex-col gap-3">
      {rows.map((u) => (
        <li key={u.id} className="flex flex-col gap-2 rounded-card border border-border p-4">
          <strong>
            <Email value={u.email} />
          </strong>
          <div className="flex flex-wrap justify-between gap-x-4 gap-y-1 text-sm">
            <span className="text-muted">
              {ROLE_LABEL[u.role]}, создан {formatDate(u.createdAt)}
            </span>
            <UserStatus active={u.active} />
          </div>
          <div className="text-sm">
            Скачиваний: <DownloadsCount user={u} />
          </div>
          <UserActions
            user={u}
            isSelf={actions.isSelf(u)}
            togglePending={actions.togglePendingId === u.id}
            onReset={() => actions.onReset(u)}
            onToggle={() => actions.onToggle(u)}
          />
        </li>
      ))}
    </ul>
  )
}
