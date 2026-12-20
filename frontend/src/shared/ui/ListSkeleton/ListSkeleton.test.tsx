import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { PAGE_SIZE } from '@/shared/lib'

import { ListSkeleton } from './ListSkeleton'

describe('ListSkeleton', () => {
  it('draws a block for every row of a page', () => {
    render(<ListSkeleton label="Загружаем" />)
    expect(screen.getByRole('status')).toHaveTextContent('Загружаем')
    expect(screen.getByRole('status').querySelectorAll('span')).toHaveLength(PAGE_SIZE)
  })
})
