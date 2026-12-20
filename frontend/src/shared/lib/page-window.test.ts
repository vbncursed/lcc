import { describe, expect, it } from 'vitest'

import { GAP, pageWindow } from './page-window'

describe('pageWindow', () => {
  it.each([
    [1, 5, [1, 2, 3, 4, 5]],
    [1, 1, [1]],
    [1, 129, [1, 2, 3, GAP, 129]],
    [2, 129, [1, 2, 3, GAP, 129]],
    [6, 129, [1, GAP, 5, 6, 7, GAP, 129]],
    [4, 129, [1, 2, 3, 4, 5, GAP, 129]],
    [128, 129, [1, GAP, 127, 128, 129]],
    [129, 129, [1, GAP, 127, 128, 129]],
    [4, 7, [1, 2, 3, 4, 5, 6, 7]],
  ])('page %i of %i', (page, count, expected) => {
    expect(pageWindow(page, count)).toEqual(expected)
  })
})
