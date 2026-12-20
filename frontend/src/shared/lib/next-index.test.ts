import { describe, expect, it } from 'vitest'

import { nextIndex } from './next-index'

describe('nextIndex', () => {
  it('wraps forward and back on the vertical axis', () => {
    expect(nextIndex('ArrowDown', 1, 2, 'vertical')).toBe(2)
    expect(nextIndex('ArrowDown', 2, 2, 'vertical')).toBe(0)
    expect(nextIndex('ArrowUp', 1, 2, 'vertical')).toBe(0)
    expect(nextIndex('ArrowUp', 0, 2, 'vertical')).toBe(2)
  })

  it(
    'treats nothing focused (-1) as before the ' +
      'first item going down and as the start going up',
    () => {
      expect(nextIndex('ArrowDown', -1, 2, 'vertical')).toBe(0)
      expect(nextIndex('ArrowUp', -1, 2, 'vertical')).toBe(2)
    },
  )

  it('uses left and right on the horizontal axis', () => {
    expect(nextIndex('ArrowRight', 2, 2, 'horizontal')).toBe(0)
    expect(nextIndex('ArrowLeft', 0, 2, 'horizontal')).toBe(2)
    expect(nextIndex('ArrowDown', 0, 2, 'horizontal')).toBeUndefined()
  })

  it('jumps to the ends and ignores other keys', () => {
    expect(nextIndex('Home', 2, 2, 'vertical')).toBe(0)
    expect(nextIndex('End', 0, 2, 'horizontal')).toBe(2)
    expect(nextIndex('a', 0, 2, 'vertical')).toBeUndefined()
  })
})
