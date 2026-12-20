import type { ReactNode } from 'react'

import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MotionConfig } from 'motion/react'
import { http, HttpResponse } from 'msw'
import { MemoryRouter, Route, Routes } from 'react-router'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import type { Role } from '@/entities/session'

import { useSessionStore } from '@/entities/session'
import { BASE, startApiServer } from '@/test/api-server'
import { setViewportWidth } from '@/test/viewport'

import { AppHeader } from './AppHeader'

const server = startApiServer()
let logouts = 0

beforeEach(() => {
  logouts = 0
  localStorage.clear()
  delete document.documentElement.dataset.theme
  server.use(
    http.post(`${BASE}/api/v1/auth/logout`, () => {
      logouts += 1
      return new HttpResponse(null, { status: 204 })
    }),
  )
})
afterEach(() => server.resetHandlers())

const signIn = (role: Role) =>
  useSessionStore.setState({ status: 'authenticated', role, email: 'ivan@gpn.test' })

function renderHeader(aside?: ReactNode, path = '/') {
  const user = userEvent.setup()
  render(
    <MotionConfig reducedMotion="always">
      <MemoryRouter initialEntries={[path]}>
        <AppHeader aside={aside} />
        <Routes>
          <Route path="/" element={<h1>Страница калькулятора</h1>} />
          <Route path="/admin/users" element={<h1>Страница админки</h1>} />
        </Routes>
      </MemoryRouter>
    </MotionConfig>,
  )
  return user
}

describe('AppHeader on desktop', () => {
  it('shows the logo, the email and the sign-out button', () => {
    signIn('user')
    renderHeader()
    expect(screen.getByRole('link', { name: /ИНТИ/ })).toBeVisible()
    expect(screen.getByText('ivan@gpn.test')).toBeVisible()
    expect(screen.getByRole('button', { name: 'Выйти' })).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Профиль' })).not.toBeInTheDocument()
  })

  it('shows the product name next to the logo, not as a link', () => {
    signIn('user')
    renderHeader()
    expect(
      screen.getByText('Модель стоимости жизненного цикла трубопроводов').closest('a'),
    ).toBeNull()
  })

  it('hides the admin button from a user', () => {
    signIn('user')
    renderHeader()
    expect(screen.queryByRole('button', { name: 'Администрирование' })).not.toBeInTheDocument()
  })

  it('shows the admin button to an admin and opens the users page', async () => {
    signIn('admin')
    const user = renderHeader()
    await user.click(screen.getByRole('button', { name: 'Администрирование' }))
    expect(await screen.findByRole('heading', { name: 'Страница админки' })).toBeVisible()
  })

  it('shows Калькулятор instead of the admin button under /admin and goes back', async () => {
    signIn('admin')
    const user = renderHeader(undefined, '/admin/users')
    expect(screen.queryByRole('button', { name: 'Администрирование' })).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Калькулятор' }))
    expect(await screen.findByRole('heading', { name: 'Страница калькулятора' })).toBeVisible()
    expect(screen.getByRole('button', { name: 'Администрирование' })).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Калькулятор' })).not.toBeInTheDocument()
  })

  it('never shows the calculator button to a user', () => {
    signIn('user')
    renderHeader(undefined, '/forbidden')
    expect(screen.queryByRole('button', { name: 'Калькулятор' })).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Администрирование' })).not.toBeInTheDocument()
  })

  it('renders the aside slot', () => {
    signIn('user')
    renderHeader(<span>Справочник версии 3</span>)
    expect(screen.getByText('Справочник версии 3')).toBeVisible()
  })

  it('shows no user parts when anonymous', () => {
    useSessionStore.setState(useSessionStore.getInitialState())
    renderHeader()
    expect(screen.queryByRole('button', { name: 'Выйти' })).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Включить тёмную тему' })).toBeVisible()
  })

  it('toggles the theme and persists it', async () => {
    signIn('user')
    const user = renderHeader()
    await user.click(screen.getByRole('button', { name: 'Включить тёмную тему' }))
    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(localStorage.getItem('theme')).toBe('dark')
    expect(screen.getByRole('button', { name: 'Включить светлую тему' })).toBeVisible()
  })

  it('signs out', async () => {
    signIn('user')
    const user = renderHeader()
    await user.click(screen.getByRole('button', { name: 'Выйти' }))
    await waitFor(() => expect(useSessionStore.getState().status).toBe('anonymous'))
    expect(logouts).toBe(1)
  })
})

describe('AppHeader on phone', () => {
  beforeEach(() => setViewportWidth(375))

  it('keeps only the logo, the theme and the profile buttons', () => {
    signIn('admin')
    renderHeader()
    expect(screen.getByRole('link', { name: /ИНТИ/ })).toBeVisible()
    expect(screen.getByRole('button', { name: 'Включить тёмную тему' })).toBeVisible()
    const profile = screen.getByRole('button', { name: 'Профиль' })
    expect(profile).toHaveAttribute('aria-haspopup', 'menu')
    expect(profile).toHaveAttribute('aria-expanded', 'false')
    expect(profile).toHaveClass('size-11')
    expect(screen.queryByText('ivan@gpn.test')).not.toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Выйти' })).not.toBeInTheDocument()
  })

  it('gives the profile menu its popover shadow', async () => {
    signIn('admin')
    renderHeader()
    await userEvent.setup().click(screen.getByRole('button', { name: 'Профиль' }))
    expect(screen.getByRole('menu').closest('.shadow-popover')).not.toBeNull()
  })

  it('shows the product name as a plain line under the header', () => {
    signIn('user')
    renderHeader()
    const name = screen.getByText('Модель стоимости жизненного цикла трубопроводов')
    expect(name.closest('a')).toBeNull()
    expect(name.closest('header')).toBeNull()
  })

  it('opens the menu with the email and the role', async () => {
    signIn('user')
    const user = renderHeader()
    const profile = screen.getByRole('button', { name: 'Профиль' })
    await user.click(profile)
    expect(profile).toHaveAttribute('aria-expanded', 'true')
    await waitFor(() => expect(screen.getByRole('menu')).toBeVisible())
    expect(screen.getByRole('menu')).not.toHaveTextContent('Вы вошли как')
    expect(screen.getByText('Вы вошли как')).toBeVisible()
    expect(screen.getByText('ivan@gpn.test')).toBeVisible()
    expect(screen.getByText('Пользователь')).toBeVisible()
    expect(screen.queryByRole('menuitem', { name: 'Администрирование' })).not.toBeInTheDocument()
    expect(screen.getByRole('menuitem', { name: 'Выйти' })).toHaveClass('min-h-11')
  })

  it('closes on Escape and returns focus to the button', async () => {
    signIn('user')
    const user = renderHeader()
    const profile = screen.getByRole('button', { name: 'Профиль' })
    await user.click(profile)
    await user.keyboard('{Escape}')
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument())
    expect(profile).toHaveFocus()
    expect(profile).toHaveAttribute('aria-expanded', 'false')
  })

  it('closes on an outside pointerdown and toggles with the button', async () => {
    signIn('user')
    const user = renderHeader()
    const profile = screen.getByRole('button', { name: 'Профиль' })
    await user.click(profile)
    await user.click(document.body)
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument())
    await user.click(profile)
    await waitFor(() => expect(screen.getByRole('menu')).toBeVisible())
    await user.click(profile)
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument())
  })

  it('moves between items with arrows, Home and End', async () => {
    signIn('admin')
    const user = renderHeader()
    await user.click(screen.getByRole('button', { name: 'Профиль' }))
    const admin = screen.getByRole('menuitem', { name: 'Администрирование' })
    const exit = screen.getByRole('menuitem', { name: 'Выйти' })
    expect(admin).toHaveFocus()
    await user.keyboard('{ArrowDown}')
    expect(exit).toHaveFocus()
    await user.keyboard('{ArrowDown}')
    expect(admin).toHaveFocus()
    await user.keyboard('{ArrowUp}')
    expect(exit).toHaveFocus()
    await user.keyboard('{Home}')
    expect(admin).toHaveFocus()
    await user.keyboard('{End}')
    expect(exit).toHaveFocus()
  })

  it('shows the admin role and navigates to the users page, closing the menu', async () => {
    signIn('admin')
    const user = renderHeader()
    await user.click(screen.getByRole('button', { name: 'Профиль' }))
    await waitFor(() => expect(screen.getByText('Администратор')).toBeVisible())
    await user.click(screen.getByRole('menuitem', { name: 'Администрирование' }))
    expect(await screen.findByRole('heading', { name: 'Страница админки' })).toBeVisible()
  })

  it('switches the menu item to Калькулятор under /admin and goes back', async () => {
    signIn('admin')
    const user = renderHeader(undefined, '/admin/users')
    await user.click(screen.getByRole('button', { name: 'Профиль' }))
    expect(screen.queryByRole('menuitem', { name: 'Администрирование' })).not.toBeInTheDocument()
    await user.click(screen.getByRole('menuitem', { name: 'Калькулятор' }))
    expect(await screen.findByRole('heading', { name: 'Страница калькулятора' })).toBeVisible()
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument())
  })

  it('signs out from the menu and closes it', async () => {
    signIn('user')
    const user = renderHeader()
    await user.click(screen.getByRole('button', { name: 'Профиль' }))
    await user.click(screen.getByRole('menuitem', { name: 'Выйти' }))
    await waitFor(() => expect(useSessionStore.getState().status).toBe('anonymous'))
    expect(logouts).toBe(1)
    expect(screen.queryByRole('menu')).not.toBeInTheDocument()
  })

  it('opens with ArrowDown on the trigger and focuses the first item', async () => {
    signIn('admin')
    const user = renderHeader()
    await user.tab()
    await user.tab()
    await user.tab()
    expect(screen.getByRole('button', { name: 'Профиль' })).toHaveFocus()
    await user.keyboard('{ArrowDown}')
    expect(await screen.findByRole('menu')).toBeInTheDocument()
    expect(screen.getByRole('menuitem', { name: 'Администрирование' })).toHaveFocus()
  })

  it.each([
    ['Tab', '{Tab}'],
    ['Shift+Tab', '{Shift>}{Tab}{/Shift}'],
  ])('closes the menu on %s and lets focus move on', async (_name, keys) => {
    signIn('user')
    const user = renderHeader()
    await user.click(screen.getByRole('button', { name: 'Профиль' }))
    const item = screen.getByRole('menuitem', { name: 'Выйти' })
    expect(item).toHaveFocus()
    await user.keyboard(keys)
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument())
    expect(item).not.toHaveFocus()
  })

  it('stays closed for keys other than ArrowDown on the trigger', async () => {
    signIn('user')
    const user = renderHeader()
    const profile = screen.getByRole('button', { name: 'Профиль' })
    profile.focus()
    await user.keyboard('{ArrowUp}')
    fireEvent.keyDown(screen.getByRole('button', { name: 'Профиль' }).closest('div')!, {
      key: 'ArrowDown',
    })
    expect(profile).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByRole('menu')).not.toBeInTheDocument()
  })

  it('keeps Escape working with focus on the second item', async () => {
    signIn('admin')
    const user = renderHeader()
    const profile = screen.getByRole('button', { name: 'Профиль' })
    await user.click(profile)
    await user.keyboard('{ArrowDown}{Escape}')
    await waitFor(() => expect(screen.queryByRole('menu')).not.toBeInTheDocument())
    expect(profile).toHaveFocus()
  })
})
