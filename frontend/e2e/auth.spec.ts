import { request } from '@playwright/test'

import { bearer, creds, expect, login, test } from './fixtures.ts'

const API = '/api/v1'

test('anonymous visitor lands on the login page without a sign-up link', async ({ page }) => {
  await page.goto('/')
  await expect(page).toHaveURL(/\/login$/)
  await expect(page.getByRole('button', { name: 'Войти' })).toBeVisible()
  await expect(page.getByText('Создать аккаунт')).toHaveCount(0)
})

test('wrong password is rejected, correct login opens the calculator', async ({ page }) => {
  await page.goto('/login')
  await page.getByLabel('Почта').fill(creds.user.email)
  await page.getByLabel('Пароль', { exact: true }).fill(`${creds.user.password}-wrong`)
  await page.getByRole('button', { name: 'Войти' }).click()
  await expect(page.getByText('Неверная почта или пароль')).toBeVisible()

  await login(page, creds.user)
  await expect(page).toHaveURL(/\/$/)
  await expect(page.getByText(creds.user.email)).toBeVisible()
  await expect(page.getByRole('button', { name: 'Администрирование' })).toHaveCount(0)
})

test('logout revokes the session on the server', async ({ page, baseURL }) => {
  const token = await login(page, creds.user)
  const refresh = (await page.context().cookies()).find((c) => c.name === 'refresh_token')
  expect(refresh, 'refresh cookie after login').toBeDefined()

  await page.getByRole('button', { name: 'Выйти' }).click()
  await expect(page).toHaveURL(/\/login$/)
  await page.reload()
  await expect(page).toHaveURL(/\/login$/)

  const api = await request.newContext({ baseURL })
  const schema = await api.get(`${API}/catalog/form-schema`, { headers: bearer(token) })
  expect(schema.status()).toBe(401)
  const replay = await api.post(`${API}/auth/refresh`, {
    headers: { Cookie: `refresh_token=${refresh?.value}` },
  })
  expect(replay.status()).toBe(401)
  await api.dispose()
})

test('a regular user cannot reach the admin area', async ({ page, baseURL }) => {
  const token = await login(page, creds.user)
  await page.goto('/admin/users')
  await expect(page.getByRole('heading', { name: 'Нет доступа' })).toBeVisible()

  const api = await request.newContext({ baseURL })
  const users = await api.get(`${API}/admin/users`, { headers: bearer(token) })
  expect(users.status()).toBe(403)
  await api.dispose()
})
