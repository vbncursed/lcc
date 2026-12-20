import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { ComparisonBars } from './ComparisonBars'

const bars = () => [...document.querySelectorAll<HTMLElement>('[data-bar]')]

describe('ComparisonBars', () => {
  it('ширина пропорциональна, максимум занимает 100%', () => {
    render(
      <ComparisonBars
        items={[
          { label: '2024', value: 200, tone: 'accent' },
          { label: '2025', value: 50, tone: 'muted' },
        ]}
      />,
    )
    expect(bars().map((b) => b.style.width)).toEqual(['100%', '25%'])
    expect(screen.getByText('2025')).toBeInTheDocument()
  })

  it('выводит значение с разделителем разрядов', () => {
    render(<ComparisonBars items={[{ label: 'а', value: 12345, tone: 'accent' }]} />)
    expect(screen.getByText('12 345')).toBeInTheDocument()
  })

  it('нулевые значения дают нулевую ширину', () => {
    render(<ComparisonBars items={[{ label: 'а', value: 0, tone: 'muted' }]} />)
    expect(bars()[0]?.style.width).toBe('0%')
  })

  it('tone выбирает цвет', () => {
    render(
      <ComparisonBars
        items={[
          { label: 'а', value: 1, tone: 'accent' },
          { label: 'б', value: 1, tone: 'muted' },
        ]}
      />,
    )
    expect(bars()[0]).toHaveClass('bg-series-objects')
    expect(bars()[1]).toHaveClass('bg-muted')
  })

  it('отрицательное и нечисловое значение дают ширину 0%', () => {
    render(
      <ComparisonBars
        items={[
          { label: 'а', value: -5, tone: 'accent' },
          { label: 'б', value: Number.NaN, tone: 'accent' },
          { label: 'в', value: 10, tone: 'accent' },
        ]}
      />,
    )
    expect(bars().map((b) => b.style.width)).toEqual(['0%', '0%', '100%'])
  })

  it('пустой список не падает', () => {
    expect(() => render(<ComparisonBars items={[]} />)).not.toThrow()
    expect(bars()).toHaveLength(0)
  })
})
