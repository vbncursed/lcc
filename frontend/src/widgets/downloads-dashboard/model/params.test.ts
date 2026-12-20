import { describe, expect, it } from 'vitest'

import { paramsSummary } from './params'

const fields = [
  { id: 'p16', label: 'Регион строительства' },
  { id: 'p18', label: 'Тип местности' },
  { id: 'p19', label: 'Уровень цен в стоимостной модели, год' },
]

describe('paramsSummary', () => {
  it('shows region and terrain when the price level is not among the values', () => {
    const params = { p108: '1 год или менее', p16: 'ХМАО', p18: 'Болото' }
    expect(paramsSummary(params, fields)).toBe('ХМАО, Болото')
  })

  it('adds the price level when it was submitted', () => {
    const params = { p16: 'ХМАО', p18: 'Болото', p19: 2026 }
    expect(paramsSummary(params, fields)).toBe('ХМАО, Болото, уровень цен 2026')
  })

  it('falls back to the first values when the schema has none of the three fields', () => {
    expect(paramsSummary({ a: '1', b: '2', c: '3', d: '4' }, [])).toBe('1, 2, 3')
  })
})
