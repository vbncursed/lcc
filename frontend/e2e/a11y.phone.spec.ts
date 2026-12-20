import { calculate, openFirstSection, seriousViolations } from './axe.ts'
import { creds, login, test, expect } from './fixtures.ts'

test('calculator on a phone: data tab, then the result tab', async ({ page }) => {
  await login(page, creds.user)
  await openFirstSection(page)
  expect(await seriousViolations(page)).toEqual([])
  await calculate(page)
  await expect(page.getByRole('tab', { name: 'Результат' })).toHaveAttribute(
    'aria-selected',
    'true',
  )
  expect(await seriousViolations(page)).toEqual([])
})
