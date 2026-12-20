import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { Card } from './Card'

describe('Card', () => {
  it('Head с aside выводит правую подпись', () => {
    render(
      <Card>
        <Card.Head aside="обновлено вчера">Каталог</Card.Head>
      </Card>,
    )
    expect(screen.getByRole('heading', { level: 2, name: 'Каталог' })).toBeInTheDocument()
    expect(screen.getByText('обновлено вчера')).toBeInTheDocument()
  })

  it("tone='deep' меняет класс", () => {
    render(
      <>
        <Card.Head>Блок</Card.Head>
        <Card.Head tone="deep">Таблица</Card.Head>
      </>,
    )
    const block = screen.getByRole('heading', { name: 'Блок' }).parentElement
    const deep = screen.getByRole('heading', { name: 'Таблица' }).parentElement
    expect(block).toHaveClass('bg-header-block')
    expect(deep).toHaveClass('bg-header-table')
  })
})
