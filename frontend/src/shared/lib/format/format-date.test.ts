import { describe, expect, it } from 'vitest'

import { formatDate } from './format-date'

describe('formatDate', () => {
  it('formats as dd.mm.yyyy', () => {
    expect(formatDate('2026-10-05T12:00:00Z', 'UTC')).toBe('05.10.2026')
  })
  it('shows the day in the given zone for a UTC-midnight timestamp', () => {
    const midnight = '2026-10-05T00:00:00Z'
    expect(formatDate(midnight, 'UTC')).toBe('05.10.2026')
    expect(formatDate(midnight, 'America/Los_Angeles')).toBe('04.10.2026')
    expect(formatDate(midnight, 'Pacific/Auckland')).toBe('05.10.2026')
  })
  it('uses the local day by default', () => {
    const d = new Date(2026, 0, 31, 0, 30)
    expect(formatDate(d.toISOString())).toBe('31.01.2026')
  })
  it('renders garbage as a dash', () => {
    expect(formatDate('nope')).toBe('—')
  })
})
