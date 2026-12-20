import { formatInteger, formatSigned } from '@/shared/lib'

import type { CalcResult, IndicatorKey, ResultView } from '../model/types'

import { INDICATORS } from '../model/indicators'

function toNumber(text: string): number | null {
  const n = text.trim() === '' ? Number.NaN : Number(text)
  return Number.isFinite(n) ? n : null
}

export function diff(gpat: string, steel: string): string | null {
  const g = toNumber(gpat)
  const s = toNumber(steel)
  return g === null || s === null ? null : String(Math.round(g - s))
}

export function savingsPercent(gpat: string, steel: string): number | null {
  const g = toNumber(gpat)
  const s = toNumber(steel)
  if (g === null || s === null || s === 0) {
    return null
  }
  return Math.round(((s - g) / s) * 1000) / 10
}

type Side = CalcResult['gpat']

const pick = (side: Side, key: IndicatorKey) => side?.[key] ?? null

function toRow({ key, label }: { key: IndicatorKey; label: string }, gpat: Side, steel: Side) {
  const g = pick(gpat, key)
  const s = pick(steel, key)
  return {
    key,
    label,
    gpat: formatInteger(g),
    steel: formatInteger(s),
    diff: formatSigned(g === null || s === null ? null : diff(g, s)),
  }
}

export function describeResult({ gpat, steel }: Pick<CalcResult, 'gpat' | 'steel'>): ResultView {
  return {
    rows: INDICATORS.map((indicator) => toRow(indicator, gpat, steel)),
    savingsPercent: gpat && steel ? savingsPercent(gpat.lcc, steel.lcc) : null,
    gpatLcc: gpat ? toNumber(gpat.lcc) : null,
    steelLcc: steel ? toNumber(steel.lcc) : null,
  }
}
