import type { Download } from '@/entities/download'

/** The part of a form field the journal needs. */
export type FieldLabel = { id: string; label: string }

const REGION = /^регион/i
const TERRAIN = /^тип местности/i
const PRICE = /^уровень цен/i
const SUMMARY_FALLBACK = 3

function valueText(value: unknown): string {
  if (Array.isArray(value)) {
    return value.map(valueText).join('; ')
  }
  const scalar =
    typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean'
  return scalar ? String(value) : ''
}

/** Region, terrain and price level found by their labels; the first values when none is found. */
export function paramsSummary(params: Download['params'], fields: readonly FieldLabel[] = []) {
  const text = (re: RegExp) => {
    const field = fields.find((f) => re.test(f.label) && valueText(params[f.id]) !== '')
    return field ? valueText(params[field.id]) : ''
  }
  // The price level is a reference field: it is rarely among the submitted values.
  const price = text(PRICE)
  const known = [text(REGION), text(TERRAIN), price && `уровень цен ${price}`].filter(Boolean)
  if (known.length > 0) {
    return known.join(', ')
  }
  return Object.values(params)
    .map(valueText)
    .filter((v) => v !== '')
    .slice(0, SUMMARY_FALLBACK)
    .join(', ')
}

/** Every submitted value with the form label, or the field id when the schema has no such field. */
export function paramEntries(params: Download['params'], fields: readonly FieldLabel[] = []) {
  const labels = new Map(fields.map((f) => [f.id, f.label]))
  return Object.entries(params).map(([id, value]) => ({
    id,
    label: labels.get(id) ?? id,
    value: valueText(value) || '—',
  }))
}
