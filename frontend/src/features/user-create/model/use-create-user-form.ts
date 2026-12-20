import { useRef, useState, type SubmitEvent } from 'react'
import { z } from 'zod'

import type { ApiProblem } from '@/shared/api'
import type { PasswordFieldHandle } from '@/shared/ui'

import { isValidPassword, PASSWORD_TOO_SHORT, type UserRole } from '@/entities/user'

import { useCreateUser, type NewUser } from './use-create-user'

type Errors = { email?: string; password?: string }

const BAD_EMAIL = 'Проверьте формат почты'
const DUPLICATE = 'Пользователь с такой почтой уже есть'

export const hasErrors = (errors: Errors) => Boolean(errors.email || errors.password)

function validate(email: string, password: string): Errors {
  const errors: Errors = {}
  if (!z.email().safeParse(email.trim()).success) {
    errors.email = BAD_EMAIL
  }
  if (!isValidPassword(password)) {
    errors.password = PASSWORD_TOO_SHORT
  }
  return errors
}

/** The field a server answer is about; undefined when it names none the form shows. */
function serverErrors({ status, field }: ApiProblem): Errors | undefined {
  if (status === 409) {
    return { email: DUPLICATE }
  }
  if (status !== 400) {
    return undefined
  }
  if (field === 'password') {
    return { password: PASSWORD_TOO_SHORT }
  }
  return field === 'email' ? { email: BAD_EMAIL } : undefined
}

export function useCreateUserForm(onCreated: (email: string) => void) {
  const [email, setEmail] = useState('')
  const [role, setRole] = useState<UserRole>('user')
  const [password, setPassword] = useState('')
  const [errors, setErrors] = useState<Errors>({})
  const passwordRef = useRef<PasswordFieldHandle>(null)
  const { mutate, reset, error, variables, isPending } = useCreateUser()

  const clear = () => {
    setEmail('')
    setRole('user')
    setPassword('')
    passwordRef.current?.hide()
    reset()
  }

  const send = (body: NewUser) =>
    mutate(body, {
      onSuccess: (created) => {
        clear()
        onCreated(created.email)
      },
      onError: (problem) => {
        const next = serverErrors(problem)
        if (next) {
          setErrors(next)
        }
      },
    })

  const onSubmit = (e: SubmitEvent<HTMLFormElement>) => {
    e.preventDefault()
    const next = validate(email, password)
    setErrors(next)
    if (!hasErrors(next)) {
      send({ email: email.trim(), role, password })
    }
  }

  return {
    values: { email, role, password },
    set: { email: setEmail, role: setRole, password: setPassword },
    errors,
    passwordRef,
    onSubmit,
    send,
    error,
    variables,
    isPending,
  }
}
