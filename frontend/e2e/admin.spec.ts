import { request } from '@playwright/test'

import { bearer, creds, expect, freshPage, login, test } from './fixtures.ts'

test('admin creates a user, who signs in, then admin disables them', async ({
  page,
  browser,
  baseURL,
  problems,
}) => {
  await login(page, creds.admin)
  await expect(page.getByRole('button', { name: 'Администрирование' })).toBeVisible()
  await page.getByRole('button', { name: 'Администрирование' }).click()
  await expect(page).toHaveURL(/\/admin\/users$/)

  const email = `e2e-${Date.now()}@example.com`
  await page.getByLabel('Электронная почта').fill(email)
  await page.getByRole('button', { name: 'Сгенерировать пароль' }).click()
  const password = await page.getByLabel('Временный пароль').inputValue()
  expect(password.length).toBeGreaterThanOrEqual(8)
  await page.getByRole('button', { name: 'Создать пользователя' }).click()
  await expect(page.getByText('Пользователь создан')).toBeVisible()
  const row = page.getByRole('row', { name: new RegExp(email) })
  await expect(row).toBeVisible()

  const fresh = await freshPage(browser, problems)
  const token = await login(fresh.page, { email, password })
  const api = await request.newContext({ baseURL })
  const before = await api.get('/api/v1/catalog/form-schema', { headers: bearer(token) })
  expect(before.status()).toBe(200)

  await row.getByRole('button', { name: `Отключить ${email}` }).click()
  await expect(row.getByText('Отключён')).toBeVisible()
  await expect
    .poll(async () =>
      (await api.get('/api/v1/catalog/form-schema', { headers: bearer(token) })).status(),
    )
    .toBe(401)
  await api.dispose()
  fresh.flush()
  await fresh.context.close()

  await page.getByLabel('Электронная почта').fill(email)
  await page.getByRole('button', { name: 'Сгенерировать пароль' }).click()
  await page.getByRole('button', { name: 'Создать пользователя' }).click()
  await expect(page.getByText('Пользователь с такой почтой уже есть')).toBeVisible()
})
