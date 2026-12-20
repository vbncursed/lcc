const MINUS = '−'
const NBSP = '\u00A0'
const DASH = '—'

function toFinite(value: string | number | null): number | null {
  if (value === null || (typeof value === 'string' && value.trim() === '')) {
    return null
  }
  const n = Number(value)
  return Number.isFinite(n) ? n : null
}

export function formatInteger(value: string | number | null): string {
  const parsed = toFinite(value)
  if (parsed === null) {
    return DASH
  }
  const rounded = Math.round(Math.abs(parsed))
  const digits = String(rounded).replaceAll(/\B(?=(\d{3})+(?!\d))/g, NBSP)
  return parsed < 0 && rounded !== 0 ? MINUS + digits : digits
}

export function formatSigned(value: string | number | null): string {
  const text = formatInteger(value)
  return (toFinite(value) ?? 0) > 0 && text !== '0' ? `+${text}` : text
}
