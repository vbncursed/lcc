import { describe, expect, it } from 'vitest'

import { formatDays } from './format-days'

describe('formatDays', () => {
  it.each([
    [1, '1 день'],
    [2, '2 дня'],
    [5, '5 дней'],
    [11, '11 дней'],
    [21, '21 день'],
    [90, '90 дней'],
  ])('declines %i', (n, text) => {
    expect(formatDays(n)).toBe(text)
  })
})
