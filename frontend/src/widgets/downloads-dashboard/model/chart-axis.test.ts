import { describe, expect, it } from 'vitest'

import { axisTop } from './chart-axis'

describe('axisTop', () => {
  it.each([
    [0, 8],
    [8, 8],
    [9, 10],
    [67, 68],
    [101, 120],
  ])('rounds %i up to %i', (max, top) => {
    expect(axisTop(max)).toBe(top)
    expect(top % 2).toBe(0)
  })
})
