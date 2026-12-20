import { expect, test as base, type Browser, type Page } from '@playwright/test'

const env = (name: string) => process.env[name] ?? ''

export const creds = {
  user: { email: env('E2E_USER_EMAIL'), password: env('E2E_USER_PASSWORD') },
  admin: { email: env('E2E_ADMIN_EMAIL'), password: env('E2E_ADMIN_PASSWORD') },
}
export type Creds = { email: string; password: string }

const REQUIRED = [
  'E2E_BASE_URL',
  'E2E_USER_EMAIL',
  'E2E_USER_PASSWORD',
  'E2E_ADMIN_EMAIL',
  'E2E_ADMIN_PASSWORD',
]

// "Failed to load resource" is the browser's note about an HTTP status; statuses are asserted by the tests.
const NETWORK_NOISE = 'Failed to load resource'

declare global {
  interface Window {
    e2eCsp?: (detail: string) => void
  }
}

export async function watch(page: Page): Promise<string[]> {
  const problems: string[] = []
  await page.exposeFunction('e2eCsp', (d: string) => problems.push(`CSP: ${d}`))
  await page.addInitScript(() =>
    document.addEventListener('securitypolicyviolation', (e) =>
      window.e2eCsp?.(`${e.violatedDirective} ${e.blockedURI}`),
    ),
  )
  page.on('console', (m) => {
    if (m.type() === 'error' && !m.text().startsWith(NETWORK_NOISE)) {
      problems.push(`console: ${m.text()}`)
    }
  })
  page.on('pageerror', (e) => problems.push(`pageerror: ${e.message}`))
  return problems
}

export const test = base.extend<{ problems: string[] }>({
  problems: [
    async ({ page }, use) => {
      const missing = REQUIRED.filter((n) => !process.env[n])
      test.skip(missing.length > 0, `e2e skipped: set ${missing.join(', ')}`)
      const problems = await watch(page)
      await use(problems)
      expect(problems, 'CSP violations and console errors').toEqual([])
    },
    { auto: true },
  ],
})

export { expect }

export async function login(page: Page, who: Creds): Promise<string> {
  await page.goto('/login')
  await page.getByLabel('Почта').fill(who.email)
  await page.getByLabel('Пароль', { exact: true }).fill(who.password)
  const response = page.waitForResponse(
    (r) => r.url().endsWith('/api/v1/auth/login') && r.request().method() === 'POST',
  )
  await page.getByRole('button', { name: 'Войти' }).click()
  const body: { access_token: string } = await (await response).json()
  await expect(
    page.getByRole('heading', { name: 'Калькулятор СЖЦ', includeHidden: true }),
  ).toBeAttached()
  return body.access_token
}

export async function freshPage(browser: Browser, problems: string[]) {
  const context = await browser.newContext({ baseURL: process.env.E2E_BASE_URL })
  const page = await context.newPage()
  const extra = await watch(page)
  return { context, page, flush: () => problems.push(...extra) }
}

export const bearer = (token: string) => ({ Authorization: `Bearer ${token}` })
