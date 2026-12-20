import { calculate, openFirstSection, seriousViolations } from './axe.ts'
import { creds, expect, login, test } from './fixtures.ts'

test('login page has no serious violations', async ({ page }) => {
  await page.goto('/login')
  await expect(page.getByRole('button', { name: 'Войти' })).toBeVisible()
  expect(await seriousViolations(page)).toEqual([])
})

test('calculator on desktop with a section open and the result visible', async ({ page }) => {
  await login(page, creds.user)
  await openFirstSection(page)
  await calculate(page)
  expect(await seriousViolations(page)).toEqual([])
})

test('admin users page and its reset modal', async ({ page }) => {
  await login(page, creds.admin)
  await page.getByRole('button', { name: 'Администрирование' }).click()
  await expect(page.getByRole('heading', { name: 'Пользователи' })).toBeVisible()
  expect(await seriousViolations(page)).toEqual([])
  await page
    .getByRole('button', { name: /^Сбросить пароль для / })
    .first()
    .click()
  await expect(page.getByRole('dialog')).toBeVisible()
  expect(await seriousViolations(page)).toEqual([])
})

test('forbidden page', async ({ page }) => {
  await login(page, creds.user)
  await page.goto('/admin/users')
  await expect(page.getByRole('heading', { name: 'Нет доступа' })).toBeVisible()
  expect(await seriousViolations(page)).toEqual([])
})
