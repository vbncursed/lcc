import { afterEach, beforeEach, expect, it, vi } from 'vitest'

import { getTheme, initTheme, setTheme } from './theme'

function mockPrefersDark(dark: boolean) {
  vi.spyOn(window, 'matchMedia').mockImplementation((query) => ({
    matches: dark,
    media: query,
    onchange: null,
    addListener: vi.fn<() => void>(),
    removeListener: vi.fn<() => void>(),
    addEventListener: vi.fn<() => void>(),
    removeEventListener: vi.fn<() => void>(),
    dispatchEvent: () => false,
  }))
}

beforeEach(() => {
  localStorage.clear()
  document.documentElement.removeAttribute('data-theme')
})
afterEach(() => vi.restoreAllMocks())

it('falls back to prefers-color-scheme without stored value', () => {
  mockPrefersDark(true)
  initTheme()
  expect(document.documentElement.dataset.theme).toBe('dark')
  expect(getTheme()).toBe('dark')
})

it('uses light when the system prefers light', () => {
  mockPrefersDark(false)
  initTheme()
  expect(getTheme()).toBe('light')
})

it('prefers the stored value over the system', () => {
  mockPrefersDark(true)
  setTheme('light')
  document.documentElement.removeAttribute('data-theme')
  initTheme()
  expect(document.documentElement.dataset.theme).toBe('light')
})
