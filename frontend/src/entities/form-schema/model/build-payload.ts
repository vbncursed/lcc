import type { FieldValues, FormField, FormSchema, Payload } from './types'

import { stripSpaces, toFraction } from './numbers'
import { isSeriesComplete } from './validation'

const normaliseNumber = (text: string) => stripSpaces(text).replace(',', '.')

function normaliseCell(field: FormField, text: string): string {
  if (field.kind !== 'number') {
    return text
  }
  return field.number_format === 'percent' ? toFraction(text) : normaliseNumber(text)
}

export function buildPayload(
  schema: FormSchema,
  values: FieldValues,
  touched: ReadonlySet<string>,
): Payload {
  const payload: Payload = {}
  for (const field of schema.fields) {
    const value = values[field.id]
    if (!touched.has(field.id) || field.mode === 'reference' || value === undefined) {
      continue
    }
    if (typeof value === 'string') {
      if (value.trim() !== '') {
        payload[field.id] = normaliseCell(field, value)
      }
    } else if (isSeriesComplete(field, value)) {
      payload[field.id] = value.map((cell) => normaliseCell(field, cell))
    }
  }
  return payload
}
