import type userEvent from '@testing-library/user-event'

import { screen } from '@testing-library/react'

export const sectionHead = (n: number) =>
  screen.getAllByRole('heading', { level: 3 })[n - 1]!.firstElementChild!

export async function openSection(user: ReturnType<typeof userEvent.setup>, n: number) {
  if (sectionHead(n).getAttribute('aria-expanded') !== 'true') {
    await user.click(sectionHead(n))
  }
}
