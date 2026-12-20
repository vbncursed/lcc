import { creds, expect, login, test } from './fixtures.ts'

test('phone layout: tabs, bottom bar, result tab after calculation, profile menu', async ({
  page,
}) => {
  await login(page, creds.user)
  const data = page.getByRole('tab', { name: 'Данные' })
  const result = page.getByRole('tab', { name: 'Результат' })
  await expect(data).toHaveAttribute('aria-selected', 'true')

  const calculate = page.getByRole('button', { name: 'Рассчитать' })
  const bar = await calculate.boundingBox()
  const viewport = page.viewportSize()
  expect(bar!.y + bar!.height).toBeGreaterThan(viewport!.height - 120)

  await calculate.click()
  await expect(result).toHaveAttribute('aria-selected', 'true')

  await page.getByRole('button', { name: 'Профиль' }).click()
  await expect(page.getByText('Вы вошли как')).toBeVisible()
})
