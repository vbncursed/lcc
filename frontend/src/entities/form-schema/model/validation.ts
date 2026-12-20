import type { FieldValues, FormField, FormSchema } from './types'

import { stripSpaces } from './numbers'

export const SERIES_LENGTH = 10

const NUMERIC = /^-?\d+([.,]\d+)?$/

export const isNumericInput = (value: string): boolean =>
  value === value.trim() && NUMERIC.test(stripSpaces(value))

export function isSeriesComplete(field: FormField, value: FieldValues[string]): boolean {
  return (
    field.mode === 'series' &&
    Array.isArray(value) &&
    value.length === SERIES_LENGTH &&
    value.every((cell) => cell.trim() !== '')
  )
}

export function findIncompleteSeries(
  schema: FormSchema,
  values: FieldValues,
  touched: ReadonlySet<string>,
): string[] {
  return schema.fields
    .filter((field) => {
      const value = values[field.id]
      if (!touched.has(field.id) || field.mode === 'reference' || value === undefined) {
        return false
      }
      const isSeries = Array.isArray(value) || field.mode === 'series'
      return isSeries && !isSeriesComplete(field, value)
    })
    .map((field) => field.id)
}
