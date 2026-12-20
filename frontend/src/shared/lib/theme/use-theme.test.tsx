import { act, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it } from 'vitest'

import { useTheme } from './use-theme'

function Probe() {
  const [theme, toggle] = useTheme()
  return (
    <button type="button" onClick={toggle}>
      {theme}
    </button>
  )
}

describe('useTheme', () => {
  beforeEach(() => {
    localStorage.clear()
    document.documentElement.dataset.theme = 'light'
  })

  it('toggles and persists the theme', () => {
    render(<Probe />)
    act(() => screen.getByRole('button').click())
    expect(document.documentElement.dataset.theme).toBe('dark')
    expect(localStorage.getItem('theme')).toBe('dark')
    expect(screen.getByRole('button')).toHaveTextContent('dark')
  })

  it('two rapid toggles end where they started', () => {
    render(<Probe />)
    act(() => {
      screen.getByRole('button').click()
      screen.getByRole('button').click()
    })
    expect(document.documentElement.dataset.theme).toBe('light')
    expect(screen.getByRole('button')).toHaveTextContent('light')
  })
})
