import { describe, expect, it } from 'vitest'

import { formatInteger, formatSigned } from './format-number'

describe('formatInteger', () => {
  it('groups digits with a no-break space', () => {
    expect(formatInteger('51653')).toBe('51 653')
  })
  it('uses the true minus sign', () => {
    expect(formatInteger('-36796')).toBe('−36 796')
  })
  it('renders null as a dash', () => {
    expect(formatInteger(null)).toBe('—')
  })
  it('rounds half away from zero', () => {
    expect(formatInteger('0.5')).toBe('1')
    expect(formatInteger('-0.5')).toBe('−1')
  })
})

describe('formatSigned', () => {
  it('prefixes positives with plus', () => {
    expect(formatSigned('14494')).toBe('+14 494')
  })
  it('leaves zero unsigned', () => {
    expect(formatSigned('0')).toBe('0')
  })
  it('keeps the minus for negatives', () => {
    expect(formatSigned(-5)).toBe('−5')
  })
})

describe('formatInteger guards', () => {
  it.each(['', 'abc', Number.NaN, Number.POSITIVE_INFINITY])('renders %j as a dash', (value) => {
    expect(formatInteger(value)).toBe('—')
  })
  it('loses digits beyond Number precision (known limit) but never prints NaN', () => {
    expect(formatInteger('12345678901234567890')).toBe(
      '12\u00A0345\u00A0678\u00A0901\u00A0234\u00A0567\u00A0000',
    )
  })
})

describe('formatSigned guards', () => {
  it('renders non-numeric input as a dash without a plus', () => {
    expect(formatSigned('abc')).toBe('—')
  })
})
