import { describe, expect, it } from 'vitest'

import type { FormSchema } from '@/entities/form-schema'

import { buildRequest, validateInput } from './prepare'

const commonField = {
  advanced: false,
  derived: false,
  group: '',
  hint: '',
  label: '',
  options: [],
  row: 0,
  subgroup: '',
}

const schema: FormSchema = {
  schema_version: 1,
  fields: [
    { ...commonField, id: 'scalar', kind: 'number', mode: 'override', number_format: 'percent' },
    { ...commonField, id: 'series', kind: 'number', mode: 'series', number_format: 'percent' },
  ],
}

describe('percent input', () => {
  it('converts each decimal percent exactly to underlying fractions', () => {
    expect(
      buildRequest(schema, {
        scalar: '3,5',
        series: '100, 3.5, 0.01, -1, 0, 1, 2, 3, 4, 1 000.25',
      }),
    ).toEqual({
      scalar: '0.035',
      series: ['1', '0.035', '0.0001', '-0.01', '0', '0.01', '0.02', '0.03', '0.04', '10.0025'],
    })
  })

  it('reports more than two decimal places without silently discarding them', () => {
    expect(validateInput(schema, { scalar: '1,234' }).scalar).toMatch(/двух знаков/)
  })
})

describe('number display', () => {
  it('groups and rounds values without binary decimal errors', async () => {
    const { displayField, displayNumber } = await import('@/entities/form-schema')
    expect(displayNumber('-1000000.995')).toBe('-1 000 001')
    expect(displayNumber('0.035', true)).toBe('3,5')
    expect(displayNumber('0.0001', true)).toBe('0,01')
    expect(displayNumber('1000000')).toBe('1 000 000')
    expect(
      displayField({ ...commonField, id: 'p19', kind: 'number', mode: 'reference' }, '2026'),
    ).toBe('2026')
  })

  it('normalizes ordinary and non-breaking spaces before sending', () => {
    expect(buildRequest(schema, { scalar: '-1\u00a0234\u202f567,89' })).toEqual({
      scalar: '-12345.6789',
    })
    expect(buildRequest(schema, { scalar: '' })).toEqual({})
  })
})

it('preserves an unknown legacy format without rounding or scaling', async () => {
  const { displayField } = await import('@/entities/form-schema')
  const field = {
    ...commonField,
    id: 'legacy',
    kind: 'number' as const,
    mode: 'override' as const,
    number_format: 'unknown' as const,
  }
  expect(displayField(field, '0.035')).toBe('0.035')
  expect(displayField(field, ['0.035', '1.23456'])).toBe('0.035, 1.23456')
})
