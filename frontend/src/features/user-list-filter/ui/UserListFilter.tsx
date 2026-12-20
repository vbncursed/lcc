import { ROLE_LABEL, type UserFilter } from '@/entities/user'
import { missingChars, searchHint } from '@/shared/lib'
import { Dropdown, TextField } from '@/shared/ui'

const ROLES: Array<{ value: UserFilter['role']; label: string }> = [
  { value: 'all', label: 'Все роли' },
  { value: 'user', label: ROLE_LABEL.user },
  { value: 'admin', label: ROLE_LABEL.admin },
]

/** What the inputs show; the debounced, trimmed query is derived by the owner. */
export type UserFilterInput = { text: string; role: UserFilter['role'] }

type Props = { value: UserFilterInput; onChange: (value: UserFilterInput) => void }

export function UserListFilter({ value, onChange }: Props) {
  return (
    <div className="flex flex-wrap items-start gap-3">
      <div className="min-w-48 flex-1">
        <TextField
          label="Поиск по почте"
          type="search"
          hideLabel
          placeholder="Поиск по почте"
          autoComplete="off"
          hintRole={missingChars(value.text) > 0 ? 'status' : undefined}
          hint={searchHint(value.text, 'пользователей')}
          value={value.text}
          onChange={(e) => onChange({ ...value, text: e.target.value })}
        />
      </div>
      <div className="w-full sm:w-52">
        <Dropdown
          label="Фильтр по роли"
          hideLabel
          value={value.role}
          options={ROLES}
          onChange={(role) => onChange({ ...value, role })}
        />
      </div>
    </div>
  )
}
