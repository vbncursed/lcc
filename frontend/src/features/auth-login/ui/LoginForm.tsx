import { useForm, type FieldErrors, type Resolver } from 'react-hook-form'
import { z } from 'zod'

import type { ApiProblem } from '@/shared/api'

import { Banner, Button, PasswordField, TextField } from '@/shared/ui'

import { useLogin, type LoginValues } from '../model/use-login'

const schema = z.object({
  email: z.string().trim().min(1, 'Введите почту').pipe(z.email('Проверьте формат почты')),
  password: z.string().min(1, 'Введите пароль'),
})

const resolver: Resolver<LoginValues> = (values) => {
  const parsed = schema.safeParse(values)
  if (parsed.success) {
    return { values: parsed.data, errors: {} }
  }
  const errors: FieldErrors<LoginValues> = {}
  for (const { path, message } of parsed.error.issues) {
    const field = path[0] === 'email' ? 'email' : 'password'
    errors[field] ??= { type: 'validation', message }
  }
  return { values: {}, errors }
}

function bannerText({ status, message }: ApiProblem): string | null {
  if (status === 400) {
    return null
  }
  if (status === 401) {
    return 'Неверная почта или пароль'
  }
  return message
}

export function LoginForm() {
  const { register, handleSubmit, setError, formState } = useForm<LoginValues>({ resolver })
  const { mutate, data: problem, isPending } = useLogin()
  const banner = problem ? bannerText(problem) : null

  const onSubmit = handleSubmit((values) =>
    mutate(values, {
      onSuccess: (failure) => {
        if (failure?.status === 400) {
          setError(
            failure.field === 'password' ? 'password' : 'email',
            {
              message: failure.message,
            },
            { shouldFocus: true },
          )
        }
      },
    }),
  )

  return (
    <form onSubmit={(e) => void onSubmit(e)} noValidate className="flex flex-col gap-4">
      {banner && <Banner>{banner}</Banner>}
      <TextField
        label="Почта"
        type="email"
        autoComplete="username"
        error={formState.errors.email?.message}
        {...register('email')}
      />
      <PasswordField
        label="Пароль"
        autoComplete="current-password"
        error={formState.errors.password?.message}
        {...register('password')}
      />
      <Button type="submit" size="touch" disabled={isPending}>
        Войти
      </Button>
    </form>
  )
}
