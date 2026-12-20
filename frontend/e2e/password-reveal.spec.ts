import type { Locator, Page } from '@playwright/test'

import { creds, expect, login, test } from './fixtures.ts'

const GENERATED = /^[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}$/

async function openAdmin(page: Page) {
  await login(page, creds.admin)
  await page.getByRole('button', { name: 'Администрирование' }).click()
  await expect(page).toHaveURL(/\/admin\/users$/)
}

async function expectRevealedGenerated(scope: Page | Locator, label: string) {
  const input = scope.getByLabel(label, { exact: true })
  await expect(input).toHaveAttribute('type', 'text')
  await expect(input).toHaveValue(GENERATED)
  const toggle = scope.getByRole('button', { name: 'Скрыть пароль' })
  await expect(toggle).toHaveAttribute('aria-pressed', 'true')
}

async function exercise(scope: Page | Locator, label: string) {
  const generate = scope.getByRole('button', { name: 'Сгенерировать пароль' })
  await generate.click()
  await expectRevealedGenerated(scope, label)
  await generate.click()
  await expectRevealedGenerated(scope, label)

  await scope.getByRole('button', { name: 'Скрыть пароль' }).click()
  await expect(scope.getByLabel(label, { exact: true })).toHaveAttribute('type', 'password')
  await generate.click()
  await expectRevealedGenerated(scope, label)

  await scope.getByRole('button', { name: 'Скрыть пароль' }).click()
  await scope.getByRole('button', { name: 'Показать пароль' }).click()
  await generate.click()
  await expectRevealedGenerated(scope, label)
}

test('generate reveals the password on the create form', async ({ page }) => {
  await openAdmin(page)
  await exercise(page, 'Временный пароль')
})

test('generate reveals the password in the reset dialog', async ({ page }) => {
  await openAdmin(page)
  await page.getByRole('button', { name: `Сбросить пароль для ${creds.user.email}` }).click()
  const dialog = page.getByRole('dialog', { name: 'Сброс пароля' })
  await exercise(dialog, 'Новый пароль')
})
