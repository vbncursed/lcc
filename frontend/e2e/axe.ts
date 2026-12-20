import { AxeBuilder } from '@axe-core/playwright'
import { expect, type Page } from '@playwright/test'

// Дизайн: решение владельца. The light accent #0097d8 on white is 3.27:1; the design tokens stay as they are,
// so only this rule is waived, on the accent text-links and on the selected calculator tab (accent text).
const ACCENT_TEXT_LINK = /class="[^"]*\btext-accent\b/
const CALC_TABS = new Set(['#calc-tab-data', '#calc-tab-result'])

export async function seriousViolations(page: Page) {
  await page.mouse.move(0, 0)
  await page.waitForFunction(() => document.getAnimations().length === 0)
  const { violations } = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze()
  return violations
    .filter((v) => v.impact === 'critical' || v.impact === 'serious')
    .map((v) => ({
      rule: v.id,
      impact: v.impact,
      targets: v.nodes
        .filter(
          (n) =>
            !(
              v.id === 'color-contrast' &&
              (ACCENT_TEXT_LINK.test(n.html) || CALC_TABS.has(n.target.join(' ')))
            ),
        )
        .map((n) => n.target.join(' ')),
    }))
    .filter((v) => v.targets.length > 0)
}

export async function openFirstSection(page: Page) {
  const head = page.getByRole('button', { name: /^1\./ })
  if ((await head.getAttribute('aria-expanded')) === 'false') {
    await head.click()
  }
}

export async function calculate(page: Page) {
  await page.getByRole('button', { name: 'Рассчитать' }).click()
  await expect(page.getByText(/ГПАТ\s(дешевле|дороже)\sстали/)).toBeVisible()
}
