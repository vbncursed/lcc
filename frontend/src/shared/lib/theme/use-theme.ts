import { useState } from 'react'

import { getTheme, setTheme, type Theme } from './theme'

export function useTheme(): [Theme, () => void] {
  const [theme, setCurrent] = useState(getTheme)
  // The DOM attribute is the source of truth, so rapid toggles never repeat a value.
  const toggle = () => {
    const next = getTheme() === 'light' ? 'dark' : 'light'
    setTheme(next)
    setCurrent(next)
  }
  return [theme, toggle]
}
