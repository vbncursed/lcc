import type { User } from '@/entities/user'

import { Button } from '@/shared/ui'

export type RowActions = {
  isSelf: (u: User) => boolean
  togglePendingId: string | undefined
  onReset: (u: User) => void
  onToggle: (u: User) => void
}

type Props = {
  user: User
  isSelf: boolean
  togglePending: boolean
  onReset: () => void
  onToggle: () => void
}

export function UserActions({ user, isSelf, togglePending, onReset, onToggle }: Props) {
  return (
    <div className="flex flex-wrap gap-2">
      <Button aria-label={`Сбросить пароль для ${user.email}`} onClick={onReset}>
        Сбросить пароль
      </Button>
      <Button
        aria-label={`${user.active ? 'Отключить' : 'Включить'} ${user.email}`}
        disabled={togglePending || isSelf}
        title={isSelf ? 'Нельзя отключить себя' : undefined}
        onClick={onToggle}
      >
        {user.active ? 'Отключить' : 'Включить'}
      </Button>
      {isSelf && <span className="self-center text-xs leading-4 text-muted">Это вы</span>}
    </div>
  )
}
