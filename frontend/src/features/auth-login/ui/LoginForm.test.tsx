import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { http, HttpResponse } from 'msw'
import { afterEach, describe, expect, it } from 'vitest'

import { BASE, startApiServer } from '@/test/api-server'

import { LoginForm } from './LoginForm'

const server = startApiServer()

afterEach(() => server.resetHandlers())

describe('LoginForm', () => {
  it('shows the wait time on 429 and keeps the submit button usable', async () => {
    server.use(
      http.post(`${BASE}/api/v1/auth/login`, () =>
        HttpResponse.json(
          { code: 'rate_limited', message: 'x' },
          { status: 429, headers: { 'Retry-After': '601' } },
        ),
      ),
    )
    render(
      <QueryClientProvider client={new QueryClient()}>
        <LoginForm />
      </QueryClientProvider>,
    )
    const user = userEvent.setup()
    await user.type(screen.getByLabelText('Почта'), 'a@b.co')
    await user.type(screen.getByLabelText('Пароль'), 'secret')
    await user.click(screen.getByRole('button', { name: 'Войти' }))
    expect(await screen.findByText('Слишком много попыток. Повторите через 11 мин.')).toBeVisible()
    expect(screen.getByRole('button', { name: 'Войти' })).toBeEnabled()
  })
})
