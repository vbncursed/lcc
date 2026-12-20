import { GeneratedPasswordField, ROLE_LABEL, type UserRole } from '@/entities/user'
import { Banner, Button, Dropdown, TextField } from '@/shared/ui'

import { hasErrors, useCreateUserForm } from '../model/use-create-user-form'

const ROLES: Array<{ value: UserRole; label: string }> = [
  { value: 'user', label: ROLE_LABEL.user },
  { value: 'admin', label: ROLE_LABEL.admin },
]

export function CreateUserForm({ onCreated }: { onCreated: (email: string) => void }) {
  const form = useCreateUserForm(onCreated)
  const { values, set, errors, variables } = form
  const shownBanner = hasErrors(errors) ? null : form.error

  return (
    <form onSubmit={form.onSubmit} noValidate className="flex flex-col gap-4">
      {shownBanner && (
        <Banner
          onRetry={variables && shownBanner.status === 503 ? () => form.send(variables) : undefined}
        >
          {shownBanner.message}
        </Banner>
      )}
      <TextField
        label="Электронная почта"
        type="email"
        placeholder="name@company.ru"
        autoComplete="off"
        value={values.email}
        onChange={(e) => set.email(e.target.value)}
        error={errors.email}
      />
      <Dropdown label="Роль" value={values.role} options={ROLES} onChange={set.role} />
      <GeneratedPasswordField
        controlRef={form.passwordRef}
        label="Временный пароль"
        value={values.password}
        onChange={set.password}
        error={errors.password}
      />
      <Button type="submit" size="touch" className="w-full" disabled={form.isPending}>
        Создать пользователя
      </Button>
    </form>
  )
}
