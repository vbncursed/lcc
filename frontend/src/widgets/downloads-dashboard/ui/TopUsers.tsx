import { Link } from 'react-router'

import type { DownloadSummary } from '@/entities/download'

import { formatInteger } from '@/shared/lib'
import { Card, Email } from '@/shared/ui'

import { USER_PARAM } from '../model/use-journal'

const plural = new Intl.PluralRules('ru')
const USERS: Record<string, string> = { one: 'пользователь', many: 'пользователей' }
const usersText = (n: number) => `${n} ${USERS[plural.select(n)] ?? 'пользователя'}`

export function TopUsers({ users }: { users: DownloadSummary['topUsers'] }) {
  const max = Math.max(1, ...users.map((u) => u.count))
  return (
    <Card className="min-w-0 md:flex-[1_1_360px]">
      <Card.Head tone="deep" align="start" aside={usersText(users.length)}>
        Больше всего скачивали
      </Card.Head>
      {users.length === 0 ? (
        <Card.Body className="text-sm text-muted">Пока нет данных</Card.Body>
      ) : (
        <Card.Body>
          <ol className="m-0 flex list-none flex-col gap-1 p-0">
            {users.map((u) => (
              <li
                key={u.userId}
                className={[
                  // Phone: the address on its own row, the bar and the number under it.
                  'grid grid-cols-[minmax(0,1fr)_44px] items-center gap-x-3 gap-y-1 pb-2',
                  'md:grid-cols-[minmax(0,2fr)_minmax(0,1fr)_44px] md:pb-0',
                ].join(' ')}
              >
                <Link
                  to={`/admin/downloads?${USER_PARAM}=${encodeURIComponent(u.userId)}`}
                  title={u.userEmail}
                  className={[
                    'col-span-2 flex min-h-11 items-center text-link underline',
                    'md:col-span-1 md:min-h-8',
                  ].join(' ')}
                >
                  <Email value={u.userEmail} />
                </Link>
                <span aria-hidden="true" className="h-2 rounded-full bg-zebra">
                  <span
                    className="block h-2 rounded-full bg-accent"
                    style={{ width: `${(u.count / max) * 100}%` }}
                  />
                </span>
                <span className="text-right font-semibold tabular-nums">
                  {formatInteger(u.count)}
                </span>
              </li>
            ))}
          </ol>
        </Card.Body>
      )}
    </Card>
  )
}
