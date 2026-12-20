import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { Brand, BrandCaption, PRODUCT_NAME } from './Brand'

describe('Brand', () => {
  it('показывает название справа от логотипа и оно не ссылка', () => {
    render(<Brand />)
    const name = screen.getByText(PRODUCT_NAME)
    expect(PRODUCT_NAME).toBe('Модель стоимости жизненного цикла трубопроводов')
    expect(name.closest('a')).toBeNull()
    expect(name).not.toHaveAttribute('tabindex')
    expect(screen.queryByRole('button', { name: PRODUCT_NAME })).not.toBeInTheDocument()
    expect(screen.getAllByRole('link')).toHaveLength(1)
  })

  it('подпись для телефона тоже не ссылка и не фокусируется', () => {
    render(<BrandCaption />)
    const name = screen.getByText(PRODUCT_NAME)
    expect(name.closest('a')).toBeNull()
    expect(name).not.toHaveAttribute('tabindex')
  })
})
