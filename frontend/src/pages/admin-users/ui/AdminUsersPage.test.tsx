import { QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MotionConfig } from 'motion/react'
import { http, HttpResponse } from 'msw'
import { setupServer } from 'msw/node'
import { MemoryRouter, Route, Routes } from 'react-router'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { z } from 'zod'

import { useSessionStore } from '@/entities/session'
import { configureApi, queryClient } from '@/shared/api'
import { setViewportWidth } from '@/test/viewport'

import { AdminUsersPage } from './AdminUsersPage'

const BASE = 'http://api.test'
const URL_USERS = `${BASE}/api/v1/admin/users`
const server = setupServer()
const onAuthLost = vi.fn<() => void>()

const NewBody = z.object({ email: z.string(), role: z.string(), password: z.string() })
const ResetBody = z.object({ new_password: z.string() })
const ActiveBody = z.object({ active: z.boolean() })

type Dto = {
  id: string
  email: string
  role: string
  active: boolean
  created_at: string
  downloads_count: number | null
}
const seed = (): Dto[] => [
  {
    id: 'u1',
    email: 'alice@gpn.ru',
    role: 'admin',
    active: true,
    created_at: '2026-01-15T12:00:00Z',
    downloads_count: 12,
  },
  {
    id: 'u2',
    email: 'bob@gpn.ru',
    role: 'user',
    active: true,
    created_at: '2026-02-03T12:00:00Z',
    downloads_count: 84,
  },
  {
    id: 'u3',
    email: 'carol@gpn.ru',
    role: 'user',
    active: false,
    created_at: '2026-03-20T12:00:00Z',
    downloads_count: 0,
  },
]
const many = (n: number): Dto[] =>
  Array.from({ length: n }, (_, i) => ({
    id: `m${i + 1}`,
    email: `member${String(i + 1).padStart(2, '0')}@gpn.ru`,
    role: 'user',
    active: true,
    created_at: '2026-04-01T12:00:00Z',
    downloads_count: i,
  }))

let users: Dto[] = []
let listUrls: URL[] = []
let bodies: Record<string, unknown> = {}
const problem = (status: number, code: string, details?: object) =>
  HttpResponse.json({ code, message: 'server text', details: details ?? null }, { status })

beforeAll(() => {
  server.listen()
  configureApi({
    baseUrl: BASE,
    getAccessToken: () => null,
    refresh: async () => 'denied',
    onAuthLost,
  })
})
afterAll(() => server.close())
beforeEach(() => {
  users = seed()
  listUrls = []
  bodies = {}
  queryClient.clear()
  useSessionStore.setState({
    status: 'authenticated',
    role: 'admin',
    email: 'alice@gpn.ru',
    userId: 'u1',
  })
  onAuthLost.mockClear()
  server.use(
    http.get(URL_USERS, ({ request }) => {
      const url = new URL(request.url)
      listUrls.push(url)
      const q = url.searchParams.get('query')
      const role = url.searchParams.get('role')
      const limit = Number(url.searchParams.get('limit') ?? 10)
      const offset = Number(url.searchParams.get('offset') ?? 0)
      const found = users.filter((u) => (!q || u.email.includes(q)) && (!role || u.role === role))
      return HttpResponse.json({ items: found.slice(offset, offset + limit), total: found.length })
    }),
    http.post(URL_USERS, async ({ request }) => {
      const body = NewBody.parse(await request.json())
      bodies.create = body
      const created = {
        id: 'u9',
        email: body.email,
        role: body.role,
        active: true,
        created_at: '2026-10-26T12:00:00Z',
        downloads_count: 0,
      }
      users.push(created)
      return HttpResponse.json(created, { status: 201 })
    }),
    http.post(`${URL_USERS}/:id/reset-password`, async ({ request, params }) => {
      bodies.reset = { id: params.id, ...ResetBody.parse(await request.json()) }
      return new HttpResponse(null, { status: 204 })
    }),
    http.post(`${URL_USERS}/:id/active`, async ({ request, params }) => {
      const { active } = ActiveBody.parse(await request.json())
      bodies.active = { id: params.id, active }
      const user = users.find((u) => u.id === params.id)!
      user.active = active
      return HttpResponse.json(user)
    }),
  )
})
afterEach(() => {
  server.resetHandlers()
  vi.useRealTimers()
})

async function setup() {
  const user = userEvent.setup()
  render(
    <MotionConfig reducedMotion="always">
      <QueryClientProvider client={queryClient}>
        <MemoryRouter initialEntries={['/admin/users']}>
          <Routes>
            <Route path="/admin/users" element={<AdminUsersPage />} />
            <Route path="/forbidden" element={<h1>Нет доступа</h1>} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>
    </MotionConfig>,
  )
  return user
}

const valueOf = (el: HTMLElement) => {
  if (!(el instanceof HTMLInputElement)) {
    throw new TypeError('not an input')
  }
  return el.value
}

const fill = async (user: ReturnType<typeof userEvent.setup>, email: string, pw: string) => {
  await user.type(emailField(), email)
  await user.type(passwordField(), pw)
}

const row = (email: string) => screen.getByRole('row', { name: new RegExp(email) })
const emailField = () => screen.getByLabelText('Электронная почта')
const passwordField = () => screen.getByLabelText('Временный пароль')

async function ready() {
  const user = await setup()
  await screen.findByText('bob@gpn.ru')
  return user
}

describe('access', () => {
  it('shows the page to an admin', async () => {
    await ready()
    expect(screen.getByRole('heading', { name: 'Новый пользователь' })).toBeVisible()
    expect(screen.getByRole('table', { name: 'Список пользователей' })).toBeVisible()
    expect(screen.getByText('3 записи')).toBeVisible()
  })
})

describe('list', () => {
  it('renders Russian role, status and local date', async () => {
    await ready()
    const alice = within(row('alice@gpn.ru'))
    expect(alice.getByText('Администратор')).toBeVisible()
    expect(alice.getByText('Активен')).toBeVisible()
    expect(alice.getByText('15.01.2026')).toBeVisible()
    expect(within(row('carol@gpn.ru')).getByText('Отключён')).toBeVisible()
    expect(within(row('bob@gpn.ru')).getByText('Пользователь')).toBeVisible()
  })

  it('links the downloads count to the journal of that user', async () => {
    await ready()
    expect(
      within(row('bob@gpn.ru')).getByRole('link', { name: 'Скачиваний у bob@gpn.ru: 84' }),
    ).toHaveAttribute('href', '/admin/downloads?user=u2')
  })

  it('shows «Нет пользователей» for an empty list', async () => {
    users = []
    await setup()
    expect(await screen.findByText('Нет пользователей')).toBeVisible()
  })

  it('sends the debounced search as query', async () => {
    await ready()
    const search = screen.getByRole('searchbox', { name: 'Поиск по почте' })
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    fireEvent.change(search, { target: { value: 'bo' } })
    fireEvent.change(search, { target: { value: 'bob' } })
    act(() => void vi.advanceTimersByTime(299))
    expect(listUrls).toHaveLength(1)
    act(() => void vi.advanceTimersByTime(1))
    vi.useRealTimers()
    await waitFor(() => expect(listUrls).toHaveLength(2))
    expect(listUrls[1]!.searchParams.get('query')).toBe('bob')
    const table = screen.getByRole('table', { name: 'Список пользователей' })
    await waitFor(() => expect(within(table).queryByText('alice@gpn.ru')).not.toBeInTheDocument())
  })

  it('sends the role filter', async () => {
    const user = await ready()
    expect(listUrls[0]!.searchParams.has('role')).toBe(false)
    await user.click(screen.getByRole('button', { name: /Фильтр по роли/ }))
    await user.click(screen.getByRole('option', { name: 'Администратор' }))
    await waitFor(() => expect(listUrls.at(-1)!.searchParams.get('role')).toBe('admin'))
    expect(listUrls.at(-1)!.searchParams.get('query')).toBeNull()
    await waitFor(() => expect(screen.queryByText('bob@gpn.ru')).not.toBeInTheDocument())
  })

  it('offers «Повторить» when the list fails with 503', async () => {
    server.use(http.get(URL_USERS, () => problem(503, 'unavailable'), { once: true }))
    const user = await setup()
    expect(await screen.findByRole('alert')).toHaveTextContent('Сервис временно недоступен')
    await user.click(screen.getByRole('button', { name: 'Повторить' }))
    expect(await screen.findByText('bob@gpn.ru')).toBeVisible()
  })
})

const rowCount = () => within(screen.getByRole('table')).getAllByRole('row').length - 1
const lastUrl = () => listUrls.at(-1)!
const typeSearch = (text: string) => {
  const search = screen.getByRole('searchbox', { name: 'Поиск по почте' })
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  fireEvent.change(search, { target: { value: text } })
  act(() => void vi.advanceTimersByTime(300))
  vi.useRealTimers()
}

describe('pages and search', () => {
  it('shows_ten_rows_and_page_controls', async () => {
    users = many(23)
    await setup()
    await screen.findByText('member01@gpn.ru')
    expect(rowCount()).toBe(10)
    expect(screen.getByText('23 записи')).toBeVisible()
    expect(screen.getByText('1–10 из 23')).toBeVisible()
    expect(screen.getByRole('button', { name: 'Назад' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Страница 3' })).toBeVisible()
    expect(lastUrl().searchParams.get('limit')).toBe('10')
    expect(lastUrl().searchParams.get('offset')).toBe('0')
  })

  it('next_page_requests_offset_ten', async () => {
    users = many(23)
    const user = await setup()
    await screen.findByText('member01@gpn.ru')
    await user.click(screen.getByRole('button', { name: 'Вперёд' }))
    expect(await screen.findByText('member11@gpn.ru')).toBeVisible()
    expect(lastUrl().searchParams.get('offset')).toBe('10')
    expect(screen.getByText('11–20 из 23')).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Страница 3' }))
    expect(await screen.findByText('member21@gpn.ru')).toBeVisible()
    expect(rowCount()).toBe(3)
  })

  it('search_below_three_chars_does_not_request_and_shows_hint', async () => {
    await ready()
    expect(screen.getByText('Ищет среди всех пользователей, от 3 символов.')).toBeVisible()
    typeSearch('bo')
    expect(await screen.findByText('Введите ещё 1 символ: поиск начинается с 3.')).toBeVisible()
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(listUrls).toHaveLength(1)
    expect(within(row('alice@gpn.ru')).getByText('Администратор')).toBeVisible()
  })

  it('search_from_three_chars_requests_server_and_resets_to_first_page', async () => {
    users = many(23)
    const user = await setup()
    await screen.findByText('member01@gpn.ru')
    await user.click(screen.getByRole('button', { name: 'Вперёд' }))
    await screen.findByText('member11@gpn.ru')
    typeSearch('member')
    await waitFor(() => expect(lastUrl().searchParams.get('query')).toBe('member'))
    expect(lastUrl().searchParams.get('offset')).toBe('0')
    expect(await screen.findByText('1–10 из 23')).toBeVisible()
  })

  it('offers to reset a search that found nobody', async () => {
    const user = await ready()
    typeSearch('qwerty')
    expect(await screen.findByText('Никого не нашли по запросу «qwerty»')).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Сбросить поиск' }))
    expect(await screen.findByText('bob@gpn.ru')).toBeVisible()
    expect(screen.getByRole('searchbox', { name: 'Поиск по почте' })).toHaveValue('')
  })

  it('shows_dash_when_downloads_count_is_null', async () => {
    users = seed()
    for (const u of users) {
      u.downloads_count = null
    }
    await ready()
    const bob = within(row('bob@gpn.ru'))
    expect(bob.getByText('—')).toBeVisible()
    expect(bob.getByText('нет данных')).toBeInTheDocument()
    expect(screen.getByText(/Счётчики скачиваний временно недоступны/)).toBeVisible()
  })

  it('shows the downloads count', async () => {
    await ready()
    expect(within(row('bob@gpn.ru')).getByText('84')).toBeVisible()
    expect(within(row('carol@gpn.ru')).getByText('0')).toBeVisible()
  })

  it('shows a zero count as plain text, not as a link to an empty journal', async () => {
    await ready()
    const carol = within(row('carol@gpn.ru'))
    expect(carol.queryByRole('link')).not.toBeInTheDocument()
    expect(within(row('bob@gpn.ru')).getByRole('link')).toHaveTextContent('84')
  })

  it('announces the changing search hint, but not the static one', async () => {
    await ready()
    expect(screen.getByText('Ищет среди всех пользователей, от 3 символов.')).not.toHaveAttribute(
      'role',
    )
    typeSearch('bo')
    expect(await screen.findByText('Введите ещё 1 символ: поиск начинается с 3.')).toHaveAttribute(
      'role',
      'status',
    )
  })

  it('scrolls the list card to its top after paging', async () => {
    users = many(23)
    const scroll = vi.spyOn(Element.prototype, 'scrollIntoView')
    const user = await setup()
    await screen.findByText('member01@gpn.ru')
    await user.click(screen.getByRole('button', { name: 'Вперёд' }))
    expect(scroll).toHaveBeenCalledWith({ block: 'start', behavior: 'smooth' })
    scroll.mockRestore()
  })

  it('renders cards instead of a table on a phone', async () => {
    setViewportWidth(390)
    await setup()
    expect(await screen.findByText('bob@gpn.ru')).toBeVisible()
    expect(screen.queryByRole('table')).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Сбросить пароль для bob@gpn.ru' })).toBeVisible()
  })
})

describe('create', () => {
  it('creates a user, clears the form, shows the note and refreshes the list', async () => {
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'Secret-pass-1')
    await user.click(screen.getByRole('button', { name: /^Роль/ }))
    await user.click(screen.getByRole('option', { name: 'Администратор' }))
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))

    expect(
      await screen.findByText('Пользователь создан. Передайте ему пароль лично.'),
    ).toBeVisible()
    expect(bodies.create).toEqual({
      email: 'dave@gpn.ru',
      role: 'admin',
      password: 'Secret-pass-1',
    })
    expect(emailField()).toHaveValue('')
    expect(passwordField()).toHaveValue('')
    expect(screen.getByRole('button', { name: /^Роль/ })).toHaveTextContent('Пользователь')
    expect(await screen.findByText('4 записи')).toBeVisible()
    expect(within(row('dave@gpn.ru')).getByText('Администратор')).toBeVisible()
    expect(document.body.textContent).not.toContain('Secret-pass-1')
    expect(screen.queryByDisplayValue('Secret-pass-1')).not.toBeInTheDocument()
  })

  it('shows a duplicate email under the email field', async () => {
    server.use(http.post(URL_USERS, () => problem(409, 'conflict')))
    const user = await ready()
    await fill(user, 'bob@gpn.ru', 'longenough')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    expect(await screen.findByText('Пользователь с такой почтой уже есть')).toBeVisible()
    expect(emailField()).toHaveAccessibleDescription('Пользователь с такой почтой уже есть')
    expect(emailField()).toHaveValue('bob@gpn.ru')
  })

  it('maps a 400 about the password to its field', async () => {
    server.use(http.post(URL_USERS, () => problem(400, 'invalid_argument', { field: 'password' })))
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'longenough')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    expect(await screen.findByText('Пароль не короче 8 символов')).toBeVisible()
  })

  it('maps a 400 about the email to its field', async () => {
    server.use(http.post(URL_USERS, () => problem(400, 'invalid_argument', { field: 'email' })))
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'longenough')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    expect(await screen.findByText('Проверьте формат почты')).toBeVisible()
  })

  it('shows a banner, not a field error, for a 400 about another field', async () => {
    server.use(http.post(URL_USERS, () => problem(400, 'invalid_argument', { field: 'role' })))
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'longenough')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Проверьте введённые данные')
    expect(screen.queryByText('Проверьте формат почты')).not.toBeInTheDocument()
  })

  it('blocks a short password and a malformed email on the client', async () => {
    let posts = 0
    server.use(
      http.post(URL_USERS, () => {
        posts += 1
        return problem(500, 'x')
      }),
    )
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'short')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    expect(await screen.findByText('Пароль не короче 8 символов')).toBeVisible()
    await user.clear(emailField())
    await user.type(emailField(), 'not-an-email')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    expect(await screen.findByText('Проверьте формат почты')).toBeVisible()
    expect(posts).toBe(0)
  })

  it('generates an apple-style password and reveals it, keeping it revealed on regenerate', async () => {
    const user = await ready()
    expect(passwordField()).toHaveAttribute('type', 'password')
    expect(passwordField()).toHaveAttribute('autocomplete', 'new-password')
    const generate = screen.getByRole('button', { name: 'Сгенерировать пароль' })
    await user.click(generate)
    const first = valueOf(passwordField())
    expect(first).toMatch(/^[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}$/)
    expect(first).toHaveLength(20)
    expect(passwordField()).toHaveAttribute('type', 'text')
    expect(screen.getByRole('button', { name: 'Скрыть пароль' })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
    expect(generate).toHaveFocus()
    await user.click(generate)
    expect(valueOf(passwordField())).not.toBe(first)
    expect(passwordField()).toHaveAttribute('type', 'text')
  })

  it('hides the generated password again after the user is created', async () => {
    const user = await ready()
    await user.type(emailField(), 'dave@gpn.ru')
    await user.click(screen.getByRole('button', { name: 'Сгенерировать пароль' }))
    expect(passwordField()).toHaveAttribute('type', 'text')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    await screen.findByText('Пользователь создан. Передайте ему пароль лично.')
    expect(passwordField()).toHaveAttribute('type', 'password')
  })

  it('offers «Повторить» after a 503 and the retry creates the user', async () => {
    server.use(http.post(URL_USERS, () => problem(503, 'unavailable'), { once: true }))
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'longenough')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    const alert = await screen.findByRole('alert')
    await user.click(within(alert).getByRole('button', { name: 'Повторить' }))
    expect(
      await screen.findByText('Пользователь создан. Передайте ему пароль лично.'),
    ).toBeVisible()
  })
})

const openReset = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(screen.getByRole('button', { name: 'Сбросить пароль для bob@gpn.ru' }))
  return screen.getByRole('dialog', { name: 'Сброс пароля' })
}

const dialogGone = () => waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())

describe('reset password', () => {
  it('sets a new password, confirms and closes the dialog', async () => {
    const user = await ready()
    const panel = await openReset(user)
    await user.type(within(panel).getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(within(panel).getByRole('button', { name: 'Сохранить пароль' }))
    expect(
      await screen.findByText('Пароль обновлён. Все сессии пользователя завершены.'),
    ).toBeVisible()
    expect(bodies.reset).toEqual({ id: 'u2', new_password: 'brand-new-pass' })
    await dialogGone()
    expect(document.body.textContent).not.toContain('brand-new-pass')
  })

  it('generates a password and can be cancelled', async () => {
    const user = await ready()
    const panel = await openReset(user)
    await user.click(within(panel).getByRole('button', { name: 'Сгенерировать пароль' }))
    expect(valueOf(within(panel).getByLabelText('Новый пароль'))).toMatch(
      /^[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}$/,
    )
    expect(within(panel).getByLabelText('Новый пароль')).toHaveAttribute('type', 'text')
    expect(within(panel).getByRole('button', { name: 'Скрыть пароль' })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
    await user.click(within(panel).getByRole('button', { name: 'Отмена' }))
    await dialogGone()
    expect(bodies.reset).toBeUndefined()
    const again = await openReset(user)
    expect(within(again).getByLabelText('Новый пароль')).toHaveAttribute('type', 'password')
  })

  it('shows the user, the hint and a masked password field described by the hint', async () => {
    const user = await ready()
    const dialog = await openReset(user)
    expect(within(dialog).getByText('bob@gpn.ru')).toBeInTheDocument()
    expect(within(dialog).getByText(/хранится только его хеш/)).toBeInTheDocument()
    const field = within(dialog).getByLabelText('Новый пароль')
    expect(field).toHaveAttribute('type', 'password')
    expect(field).toHaveAttribute('autocomplete', 'new-password')
    expect(field).toHaveAttribute('placeholder', 'Не короче 8 символов')
    expect(field).toHaveAccessibleDescription(/хранится только его хеш/)
  })

  it.each(['Закрыть', 'Отмена'])('discards the typed password on «%s»', async (name) => {
    const user = await ready()
    const trigger = screen.getByRole('button', { name: 'Сбросить пароль для bob@gpn.ru' })
    const dialog = await openReset(user)
    await user.type(within(dialog).getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(within(dialog).getByRole('button', { name }))
    await dialogGone()
    expect(trigger).toHaveFocus()
    await openReset(user)
    expect(screen.getByLabelText('Новый пароль')).toHaveValue('')
    expect(bodies.reset).toBeUndefined()
  })

  it('discards the typed password on a backdrop click', async () => {
    const user = await ready()
    const dialog = await openReset(user)
    await user.type(within(dialog).getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(screen.getByTestId('modal-backdrop'))
    await dialogGone()
    await openReset(user)
    expect(screen.getByLabelText('Новый пароль')).toHaveValue('')
  })

  it('retries from the dialog banner after a 503', async () => {
    server.use(
      http.post(`${URL_USERS}/:id/reset-password`, () => problem(503, 'unavailable'), {
        once: true,
      }),
    )
    const user = await ready()
    const dialog = await openReset(user)
    await user.type(within(dialog).getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(within(dialog).getByRole('button', { name: 'Сохранить пароль' }))
    const alert = await within(dialog).findByRole('alert')
    await user.click(within(alert).getByRole('button', { name: 'Повторить' }))
    expect(
      await screen.findByText('Пароль обновлён. Все сессии пользователя завершены.'),
    ).toBeVisible()
    expect(bodies.reset).toEqual({ id: 'u2', new_password: 'brand-new-pass' })
  })

  it('rejects a short password without a request', async () => {
    const user = await ready()
    const panel = await openReset(user)
    await user.type(within(panel).getByLabelText('Новый пароль'), '1234567')
    await user.click(within(panel).getByRole('button', { name: 'Сохранить пароль' }))
    expect(await within(panel).findByText('Пароль не короче 8 символов')).toBeVisible()
    expect(bodies.reset).toBeUndefined()
  })

  it('shows a 404 for an unknown user', async () => {
    server.use(http.post(`${URL_USERS}/:id/reset-password`, () => problem(404, 'not_found')))
    const user = await ready()
    const panel = await openReset(user)
    await user.type(within(panel).getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(within(panel).getByRole('button', { name: 'Сохранить пароль' }))
    const alert = await within(panel).findByRole('alert')
    expect(alert).toHaveTextContent('Пользователь не найден')
    expect(panel).toBeVisible()
  })

  it('shows the permission banner inside the dialog on 403', async () => {
    server.use(http.post(`${URL_USERS}/:id/reset-password`, () => problem(403, 'forbidden')))
    const user = await ready()
    const panel = await openReset(user)
    await user.type(within(panel).getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(within(panel).getByRole('button', { name: 'Сохранить пароль' }))
    expect(await within(panel).findByRole('alert')).toHaveTextContent('Недостаточно прав')
    expect(within(panel).queryByRole('button', { name: 'Повторить' })).not.toBeInTheDocument()
  })
})

describe('enable and disable', () => {
  it('disables a user, then enables them back', async () => {
    const user = await ready()
    await user.click(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' }))
    await waitFor(() => expect(within(row('bob@gpn.ru')).getByText('Отключён')).toBeVisible())
    expect(bodies.active).toEqual({ id: 'u2', active: false })
    await user.click(screen.getByRole('button', { name: 'Включить bob@gpn.ru' }))
    await waitFor(() => expect(within(row('bob@gpn.ru')).getByText('Активен')).toBeVisible())
    expect(bodies.active).toEqual({ id: 'u2', active: true })
  })

  it('shows the 409 banner for yourself or the last admin', async () => {
    server.use(http.post(`${URL_USERS}/:id/active`, () => problem(409, 'conflict')))
    const user = await ready()
    await user.click(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Нельзя отключить себя или последнего администратора.',
    )
    expect(within(row('bob@gpn.ru')).getByText('Активен')).toBeVisible()
  })

  it('repeats the request after a 503', async () => {
    server.use(
      http.post(`${URL_USERS}/:id/active`, () => problem(503, 'unavailable'), { once: true }),
    )
    const user = await ready()
    await user.click(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' }))
    const alert = await screen.findByRole('alert')
    await user.click(within(alert).getByRole('button', { name: 'Повторить' }))
    await waitFor(() => expect(within(row('bob@gpn.ru')).getByText('Отключён')).toBeVisible())
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })
})

describe('focus and keyboard', () => {
  it('moves focus into the password field, Escape closes and returns focus to the row button', async () => {
    const user = await ready()
    const trigger = screen.getByRole('button', { name: 'Сбросить пароль для bob@gpn.ru' })
    await user.click(trigger)
    expect(screen.getByLabelText('Новый пароль')).toHaveFocus()
    await user.keyboard('{Escape}')
    await dialogGone()
    expect(trigger).toHaveFocus()
  })

  it('returns focus to the row button after Отмена and after Сохранить', async () => {
    const user = await ready()
    const trigger = screen.getByRole('button', { name: 'Сбросить пароль для bob@gpn.ru' })
    await user.click(trigger)
    await user.click(screen.getByRole('button', { name: 'Отмена' }))
    await dialogGone()
    expect(trigger).toHaveFocus()
    await user.click(trigger)
    await user.type(screen.getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(screen.getByRole('button', { name: 'Сохранить пароль' }))
    await screen.findByText('Пароль обновлён. Все сессии пользователя завершены.')
    await dialogGone()
    expect(trigger).toHaveFocus()
  })
})

describe('own account', () => {
  it('does not offer disabling yourself', async () => {
    await ready()
    const own = screen.getByRole('button', { name: 'Отключить alice@gpn.ru' })
    expect(own).toBeDisabled()
    expect(own).toHaveAttribute('title', 'Нельзя отключить себя')
    expect(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' })).toBeEnabled()
    expect(within(row('alice@gpn.ru')).getByText('Это вы')).toBeVisible()
    expect(within(row('bob@gpn.ru')).queryByText('Это вы')).not.toBeInTheDocument()
  })

  it('falls back to the email when the token has no id', async () => {
    useSessionStore.setState({ userId: null, email: 'ALICE@gpn.ru' })
    await ready()
    expect(screen.getByRole('button', { name: 'Отключить alice@gpn.ru' })).toBeDisabled()
  })

  it('matches by id first: another row with the same email text stays enabled', async () => {
    useSessionStore.setState({ userId: 'u2' })
    await ready()
    expect(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Отключить alice@gpn.ru' })).toBeEnabled()
  })
})

const lingering = (pw: string) =>
  queryClient
    .getMutationCache()
    .getAll()
    .map((m) => JSON.stringify(m.state.variables ?? null))
    .filter((v) => v.includes(pw))

describe('temporary password lifetime', () => {
  it('does not keep the created password in mutation state', async () => {
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'Secret-pass-1')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    await screen.findByText('Пользователь создан. Передайте ему пароль лично.')
    await waitFor(() => expect(lingering('Secret-pass-1')).toEqual([]))
  })

  it('does not keep the reset password in mutation state', async () => {
    const user = await ready()
    await openReset(user)
    await user.type(screen.getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(screen.getByRole('button', { name: 'Сохранить пароль' }))
    await screen.findByText('Пароль обновлён. Все сессии пользователя завершены.')
    await waitFor(() => expect(lingering('brand-new-pass')).toEqual([]))
  })
})

describe('errors', () => {
  it('redirects to /forbidden when the list answers 403', async () => {
    server.use(http.get(URL_USERS, () => problem(403, 'forbidden')))
    await setup()
    expect(await screen.findByRole('heading', { name: 'Нет доступа' })).toBeVisible()
  })

  it('shows the permission banner when an action answers 403', async () => {
    server.use(http.post(`${URL_USERS}/:id/active`, () => problem(403, 'forbidden')))
    const user = await ready()
    await user.click(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Недостаточно прав для этого действия',
    )
    expect(screen.queryByRole('button', { name: 'Повторить' })).not.toBeInTheDocument()
  })

  it('reports a lost session on 401 and shows a banner', async () => {
    server.use(http.get(URL_USERS, () => problem(401, 'unauthorized')))
    await setup()
    expect(await screen.findByRole('alert')).toHaveTextContent('Нужно войти в систему')
    expect(onAuthLost).toHaveBeenCalled()
  })

  it('offers «Повторить» for the list after a network error', async () => {
    server.use(http.get(URL_USERS, () => HttpResponse.error(), { once: true }))
    const user = await setup()
    expect(await screen.findByRole('alert')).toHaveTextContent('Сервис временно недоступен')
    await user.click(screen.getByRole('button', { name: 'Повторить' }))
    expect(await screen.findByText('bob@gpn.ru')).toBeVisible()
  })

  it('does not offer «Повторить» for create after a network error', async () => {
    server.use(http.post(URL_USERS, () => HttpResponse.error()))
    const user = await ready()
    await fill(user, 'dave@gpn.ru', 'longenough')
    await user.click(screen.getByRole('button', { name: 'Создать пользователя' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Сервис временно недоступен')
    expect(screen.queryByRole('button', { name: 'Повторить' })).not.toBeInTheDocument()
  })

  it('clears the action banner when another action starts or the filter changes', async () => {
    server.use(http.post(`${URL_USERS}/:id/active`, () => problem(409, 'conflict'), { once: true }))
    const user = await ready()
    await user.click(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' }))
    await screen.findByRole('alert')
    await user.click(screen.getByRole('button', { name: 'Сбросить пароль для bob@gpn.ru' }))
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Отмена' }))
    await dialogGone()
    server.use(http.post(`${URL_USERS}/:id/active`, () => problem(409, 'conflict'), { once: true }))
    await user.click(screen.getByRole('button', { name: 'Отключить bob@gpn.ru' }))
    await screen.findByRole('alert')
    await user.click(screen.getByRole('button', { name: /Фильтр по роли/ }))
    await user.click(screen.getByRole('option', { name: 'Пользователь' }))
    await waitFor(() => expect(screen.queryByRole('alert')).not.toBeInTheDocument())
  })

  it('clears the reset note when the filter changes', async () => {
    const user = await ready()
    await openReset(user)
    await user.type(screen.getByLabelText('Новый пароль'), 'brand-new-pass')
    await user.click(screen.getByRole('button', { name: 'Сохранить пароль' }))
    await screen.findByText('Пароль обновлён. Все сессии пользователя завершены.')
    await user.click(screen.getByRole('button', { name: /Фильтр по роли/ }))
    await user.click(screen.getByRole('option', { name: 'Администратор' }))
    await waitFor(() =>
      expect(
        screen.queryByText('Пароль обновлён. Все сессии пользователя завершены.'),
      ).not.toBeInTheDocument(),
    )
  })
})
