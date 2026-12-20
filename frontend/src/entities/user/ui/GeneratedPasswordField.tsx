import { useId, type ReactNode, type RefObject } from 'react'

import { Button, PasswordField, type PasswordFieldHandle } from '@/shared/ui'

import { generatePassword } from '../lib/generate-password'

type Props = {
  label: string
  value: string
  onChange: (value: string) => void
  error?: string
  controlRef: RefObject<PasswordFieldHandle | null>
  /** Appended to the shared hint. */
  hint?: ReactNode
}

export function GeneratedPasswordField({ label, value, onChange, error, controlRef, hint }: Props) {
  const hintId = useId()
  return (
    <div className="flex flex-col gap-2">
      <PasswordField
        controlRef={controlRef}
        label={label}
        autoComplete="new-password"
        describedBy={hintId}
        placeholder="Не короче 8 символов"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        error={error}
      />
      <Button
        size="touch"
        className="w-full"
        onClick={() => {
          onChange(generatePassword())
          controlRef.current?.reveal()
        }}
      >
        Сгенерировать пароль
      </Button>
      <p id={hintId} className="text-xs leading-4 text-muted">
        Не короче 8 символов. Передайте пароль пользователю лично: хранится только его хеш, повторно
        показать пароль нельзя.{hint && <> {hint}</>}
      </p>
    </div>
  )
}
