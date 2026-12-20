import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'

import { ThemeButton } from './ThemeButton'

describe('ThemeButton', () => {
  it('подпись зависит от темы', () => {
    const { rerender } = render(<ThemeButton theme="light" onToggle={() => {}} />)
    expect(screen.getByRole('button', { name: 'Включить тёмную тему' })).toBeInTheDocument()
    rerender(<ThemeButton theme="dark" onToggle={() => {}} />)
    expect(screen.getByRole('button', { name: 'Включить светлую тему' })).toBeInTheDocument()
  })

  it('по клику вызывает onToggle', async () => {
    const onToggle = vi.fn<() => void>()
    render(<ThemeButton theme="light" onToggle={onToggle} />)
    await userEvent.click(screen.getByRole('button'))
    expect(onToggle).toHaveBeenCalledTimes(1)
  })
})
