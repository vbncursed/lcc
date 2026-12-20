import { render, screen } from '@testing-library/react'
import { MemoryRouter } from 'react-router'
import { afterEach, expect, it, vi } from 'vitest'

import { useSessionStore } from '@/entities/session'

import { AppRoutes } from './AppRoutes'

it('renders the ui kit at /ui-kit in DEV', async () => {
  render(
    <MemoryRouter initialEntries={['/ui-kit']}>
      <AppRoutes />
    </MemoryRouter>,
  )
  expect(
    await screen.findByRole(
      'heading',
      { level: 1, name: 'Галерея компонентов' },
      { timeout: 5000 },
    ),
  ).toBeVisible()
})

afterEach(() => {
  vi.unstubAllEnvs()
  vi.resetModules()
})

it('has no /ui-kit route when DEV is false', async () => {
  vi.stubEnv('DEV', false)
  vi.resetModules()
  const { AppRoutes: ProdRoutes } = await import('./AppRoutes')
  render(
    <MemoryRouter initialEntries={['/ui-kit']}>
      <ProdRoutes />
    </MemoryRouter>,
  )
  expect(screen.queryByRole('heading', { name: 'Галерея компонентов' })).not.toBeInTheDocument()
})

it('shows a calm loading status while a lazy page chunk loads', async () => {
  render(
    <MemoryRouter initialEntries={['/no-such-page']}>
      <AppRoutes />
    </MemoryRouter>,
  )
  expect(screen.getByRole('status')).toHaveTextContent('Загрузка…')
  expect(await screen.findByRole('heading', { name: 'Страница не найдена' })).toBeVisible()
  expect(screen.queryByRole('status')).not.toBeInTheDocument()
})

it('non_admin_is_redirected_to_forbidden', async () => {
  useSessionStore.setState({ status: 'authenticated', role: 'user', email: 'u@gpn.test' })
  render(
    <MemoryRouter initialEntries={['/admin/downloads']}>
      <AppRoutes />
    </MemoryRouter>,
  )
  expect(await screen.findByRole('heading', { name: 'Нет доступа' })).toBeVisible()
  expect(screen.queryByRole('heading', { name: 'Скачивания' })).not.toBeInTheDocument()
})
