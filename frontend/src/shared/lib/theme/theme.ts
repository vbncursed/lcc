import { safeStorage } from './safe-storage'

export type Theme = 'light' | 'dark'

const KEY = 'theme'

export function getTheme(): Theme {
  return document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light'
}

export function setTheme(theme: Theme): void {
  document.documentElement.dataset.theme = theme
  safeStorage.setItem(KEY, theme)
}

export function initTheme(): void {
  const stored = safeStorage.getItem(KEY)
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches
  const fallback: Theme = prefersDark ? 'dark' : 'light'
  document.documentElement.dataset.theme =
    stored === 'light' || stored === 'dark' ? stored : fallback
}
