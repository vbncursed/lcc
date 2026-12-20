import type { FormField } from './types'

export const stripSpaces = (text: string) => text.replaceAll(/[ \u00a0\u202f]/g, '')

function shiftDecimal(text: string, places: number): string {
  const normalized = stripSpaces(text).replace(',', '.')
  const match = /^(-?)(\d+)(?:\.(\d+))?$/.exec(normalized)
  if (!match) {
    return normalized
  }
  const [, sign, integer, fraction = ''] = match
  const digits = `${integer}${fraction}`
  const point = (integer ?? '').length + places
  let shifted = `${digits.slice(0, point)}.${digits.slice(point)}`
  if (point <= 0) {
    shifted = `0.${'0'.repeat(-point)}${digits}`
  } else if (point >= digits.length) {
    shifted = `${digits}${'0'.repeat(point - digits.length)}`
  }
  const [whole, decimals = ''] = shifted.split('.')
  const result = `${(whole ?? '').replace(/^0+(?=\d)/, '')}${decimals.replace(/0+$/, '') ? `.${decimals.replace(/0+$/, '')}` : ''}`
  return result === '0' ? '0' : `${sign}${result}`
}

export const toFraction = (text: string) => shiftDecimal(text, -2)

function roundTwo(text: string): string {
  const match = /^(-?)(\d+)(?:\.(\d+))?$/.exec(text)
  if (!match) {
    return text
  }
  const [, sign, integer, fraction = ''] = match
  if (fraction.length <= 2) {
    return text
  }
  const cents = BigInt(`${integer}${fraction.slice(0, 2)}`) + (Number(fraction[2]) >= 5 ? 1n : 0n)
  const digits = cents.toString().padStart(3, '0')
  return `${sign}${digits.slice(0, -2)}.${digits.slice(-2).replace(/0+$/, '')}`.replace(/\.$/, '')
}

export function displayNumber(text: string, percent = false, separator = ','): string {
  const value = percent ? shiftDecimal(text, 2) : stripSpaces(text).replace(',', '.')
  const rounded = roundTwo(value)
  if (!/^-?\d+(?:\.\d*)?$/.test(rounded)) {
    return text
  }
  const [integer, fraction] = rounded.split('.')
  return `${(integer ?? '').replaceAll(/\B(?=(\d{3})+(?!\d))/g, ' ')}${fraction !== undefined ? separator + fraction : ''}`
}

export function displayField(
  field: FormField,
  value: string | string[] | null | undefined,
): string {
  if (value === null || value === undefined) {
    return '—'
  }
  if (field.number_format === 'unknown') {
    return Array.isArray(value) ? value.join(', ') : value
  }
  if (field.id === 'p19' && typeof value === 'string') {
    return value
  }
  const percent = field.number_format === 'percent'
  if (Array.isArray(value)) {
    return value.map((cell) => displayNumber(cell, percent, '.')).join(', ')
  }
  return field.kind === 'number' || /^-?\d+(?:[.,]\d+)?$/.test(value)
    ? displayNumber(value, percent)
    : value
}

export const fieldLabel = (field: FormField) =>
  field.number_format === 'percent' && !/%\s*$/.test(field.label)
    ? `${field.label}, %`
    : field.label
