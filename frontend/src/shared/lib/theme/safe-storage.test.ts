import { afterEach, expect, it, vi } from 'vitest'

import { safeStorage } from './safe-storage'

afterEach(() => vi.restoreAllMocks())

it('does not throw when localStorage throws', () => {
  vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
    throw new Error('denied')
  })
  vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('denied')
  })
  expect(safeStorage.getItem('k')).toBeNull()
  expect(() => safeStorage.setItem('k', 'v')).not.toThrow()
})

it('round-trips values', () => {
  safeStorage.setItem('k', 'v')
  expect(safeStorage.getItem('k')).toBe('v')
})
