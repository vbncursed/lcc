import { useId, useRef, useState, type SubmitEvent } from 'react'

import {
  GeneratedPasswordField,
  isRetryable,
  isValidPassword,
  PASSWORD_TOO_SHORT,
  type User,
} from '@/entities/user'
import { Banner, Button, Modal, type PasswordFieldHandle } from '@/shared/ui'

import { useResetPassword } from '../model/use-user-actions'

type Props = { user: User; open: boolean; onDone: () => void; onClose: () => void }

export function ResetPasswordDialog({ user, open, onDone, onClose }: Props) {
  const formId = useId()
  const [password, setPassword] = useState('')
  const [invalid, setInvalid] = useState(false)
  const field = useRef<PasswordFieldHandle>(null)
  const { mutate, reset, error, isPending } = useResetPassword()

  const discard = () => {
    setPassword('')
    field.current?.hide()
    setInvalid(false)
    reset()
  }

  const close = () => {
    discard()
    onClose()
  }

  const send = () =>
    mutate(
      { id: user.id, password },
      {
        onSuccess: () => {
          discard()
          onDone()
        },
      },
    )

  const onSubmit = (e: SubmitEvent<HTMLFormElement>) => {
    e.preventDefault()
    const ok = isValidPassword(password)
    setInvalid(!ok)
    if (ok) {
      send()
    }
  }

  const failure = error && (error.status === 404 ? 'Пользователь не найден' : error.message)

  return (
    <Modal
      open={open}
      onClose={close}
      title="Сброс пароля"
      footer={
        <>
          <Button size="touch" onClick={close}>
            Отмена
          </Button>
          <Button type="submit" form={formId} size="touch" disabled={isPending}>
            Сохранить пароль
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={onSubmit} noValidate className="flex flex-col gap-4">
        <p className="text-sm leading-5">
          Пользователь: <strong className="font-semibold wrap-anywhere">{user.email}</strong>
        </p>
        <GeneratedPasswordField
          controlRef={field}
          label="Новый пароль"
          value={password}
          onChange={setPassword}
          error={invalid ? PASSWORD_TOO_SHORT : undefined}
          hint="Все сессии пользователя будут завершены."
        />
        {failure && <Banner onRetry={isRetryable(error) ? send : undefined}>{failure}</Banner>}
      </form>
    </Modal>
  )
}
