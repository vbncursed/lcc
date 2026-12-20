import { Link } from 'react-router'

import type { User } from '@/entities/user'

export function UserStatus({ active }: { active: boolean }) {
  return (
    <span className="inline-flex items-center gap-2">
      <span
        aria-hidden="true"
        className={`size-2 rounded-full ${active ? 'bg-series-min' : 'bg-muted'}`}
      />
      {active ? 'Активен' : 'Отключён'}
    </span>
  )
}

/** null means the downloads service did not answer. */
export function DownloadsCount({ user }: { user: User }) {
  const count = user.downloadsCount
  if (count === null) {
    return (
      <>
        <span aria-hidden="true">—</span>
        <span className="sr-only">нет данных</span>
      </>
    )
  }
  if (count === 0) {
    return <span className="font-semibold">0</span>
  }
  return (
    <Link
      to={`/admin/downloads?user=${encodeURIComponent(user.id)}`}
      aria-label={`Скачиваний у ${user.email}: ${count}`}
      className="inline-flex min-h-11 min-w-11 items-center font-semibold text-link underline"
    >
      {count}
    </Link>
  )
}
