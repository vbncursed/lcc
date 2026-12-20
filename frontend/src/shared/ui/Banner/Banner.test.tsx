import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'

import { Banner } from './Banner'

describe('Banner', () => {
  it('выводит детей внутри alert', () => {
    render(<Banner>Расчёт невозможен</Banner>)
    expect(screen.getByRole('alert')).toHaveTextContent('Расчёт невозможен')
  })

  it('role можно заменить', () => {
    render(<Banner role="status">Готово</Banner>)
    expect(screen.getByRole('status')).toBeInTheDocument()
  })

  it('иконка скрыта от скринридеров', () => {
    render(<Banner>Текст</Banner>)
    expect(screen.getByRole('alert').querySelector('svg')).toHaveAttribute('aria-hidden', 'true')
  })

  it('использует классы error', () => {
    render(<Banner>Текст</Banner>)
    const banner = screen.getByRole('alert')
    expect(banner).toHaveClass('bg-error-bg', 'border-error', 'rounded-control')
    expect(banner.querySelector('svg')).toHaveClass('text-error')
  })
})

describe('Banner retry', () => {
  it('shows «Повторить» only when onRetry is given and calls it', async () => {
    const onRetry = vi.fn<() => void>()
    const { rerender } = render(<Banner>Сбой</Banner>)
    expect(screen.queryByRole('button', { name: 'Повторить' })).not.toBeInTheDocument()
    rerender(<Banner onRetry={onRetry}>Сбой</Banner>)
    await userEvent.click(screen.getByRole('button', { name: 'Повторить' }))
    expect(onRetry).toHaveBeenCalledOnce()
  })
})
