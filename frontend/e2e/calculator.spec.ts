import type { Page } from '@playwright/test'

import { readFile } from 'node:fs/promises'

import { creds, expect, login, test } from './fixtures.ts'

const grouped = (value: string) =>
  Math.round(Number(value))
    .toString()
    .replaceAll(/\B(?=(\d{3})+(?!\d))/g, ' ')
const squash = (text: string | null) => (text ?? '').replaceAll(/\s+/g, ' ').trim()

type CalcResponse = { gpat: { lcc: string }; steel: { lcc: string } }

async function openSection(page: Page, prefix: RegExp) {
  const head = page.getByRole('button', { name: prefix })
  if ((await head.getAttribute('aria-expanded')) === 'false') {
    await head.click()
  }
}

test.beforeEach(async ({ page }) => {
  await login(page, creds.user)
})

test('calculation shows the SJC row and the savings sentence', async ({ page }) => {
  const calc = page.waitForResponse(
    (r) => r.url().endsWith('/api/v1/calc') && r.request().method() === 'POST',
  )
  await page.getByRole('button', { name: 'Рассчитать' }).click()
  const body: CalcResponse = await (await calc).json()

  const row = page
    .getByRole('row')
    .filter({ has: page.getByRole('cell', { name: 'СЖЦ', exact: true }) })
  await expect(row).toBeVisible()
  const cells = (await row.getByRole('cell').allTextContents()).map(squash)
  expect(cells.slice(1, 3)).toEqual([grouped(body.gpat.lcc), grouped(body.steel.lcc)].map(squash))
  await expect(page.getByText(/ГПАТ\s(дешевле|дороже)\sстали\sна\s.+\s%/)).toBeVisible()
})

test('dependent pressure list follows the medium and opens under its trigger', async ({ page }) => {
  await openSection(page, /^2\./)
  await openSection(page, /^1\./)
  const medium = page.getByRole('button', { name: /Транспортируемая среда/ })
  const pressure = page.getByRole('button', { name: /Давление, атм/ })
  const optionCount = async () => {
    await pressure.click()
    const listbox = page.getByRole('listbox', { name: 'Давление, атм' })
    await expect(listbox).toBeVisible()
    const options = await listbox.getByRole('option').allTextContents()
    await pressure.click()
    return options.map(squash)
  }

  await medium.click()
  await page.getByRole('option', { name: 'Нефть', exact: true }).click()
  const oil = await optionCount()
  await medium.click()
  await page.getByRole('option', { name: 'Газ', exact: true }).click()
  const gas = await optionCount()
  expect(gas).not.toEqual(oil)
  expect(gas).not.toContain('200')

  const terrain = page.getByRole('button', { name: /Тип местности/ })
  await terrain.click()
  const list = await page.getByRole('listbox', { name: 'Тип местности' }).boundingBox()
  const trigger = await terrain.boundingBox()
  const hint = await page.locator('#f-p18-hint').boundingBox()
  expect(list && trigger && hint).toBeTruthy()
  expect(list!.y).toBeGreaterThanOrEqual(trigger!.y + trigger!.height)
  expect(list!.y).toBeLessThan(hint!.y)
})

test('Excel export downloads a non-empty xlsx', async ({ page }) => {
  const download = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Скачать Excel' }).click()
  const file = await download
  expect(file.suggestedFilename()).toMatch(/\.xlsx$/)
  const bytes = await readFile(await file.path())
  expect(bytes.length).toBeGreaterThan(10 * 1024)
  expect(bytes.subarray(0, 2).toString('latin1')).toBe('PK')
})

for (const size of [
  { width: 1280, height: 800 },
  { width: 390, height: 844 },
]) {
  test(`last dropdown of an open section is not clipped at ${size.width}px`, async ({ page }) => {
    await page.setViewportSize(size)
    await openSection(page, /^1\./)
    const region = page.getByRole('region', { name: /^1\./ })
    const triggers = region.locator('button[aria-haspopup="listbox"]')
    const last = triggers.last()
    await last.scrollIntoViewIfNeeded()
    await last.click()
    const options = page.getByRole('listbox').getByRole('option')
    const box = await options.last().boundingBox()
    expect(box).toBeTruthy()
    const topmost = await page.evaluate(
      ([x, y]) => document.elementFromPoint(x, y)?.closest('[role="option"]') !== null,
      [box!.x + box!.width / 2, box!.y + box!.height / 2],
    )
    expect(topmost).toBe(true)
  })
}
