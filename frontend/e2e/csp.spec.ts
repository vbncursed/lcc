import { expect, test } from './fixtures.ts'

test('the page loads without any CSP violation', async ({ page, problems }) => {
  await page.goto('/login')
  await expect(page.getByRole('button', { name: 'Войти' })).toBeVisible()
  expect(problems).toEqual([])
})
