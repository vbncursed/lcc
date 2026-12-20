import type { CalcResultDto, VariantDto } from '@/shared/api'

export type CalcResult = CalcResultDto
export type Variant = VariantDto
export type IndicatorKey = Exclude<keyof VariantDto, 'breakdown'>
export type ResultRow = {
  key: IndicatorKey
  label: string
  gpat: string
  steel: string
  diff: string
}
export type ResultView = {
  rows: ResultRow[]
  savingsPercent: number | null
  /** Parsed lcc values; null when missing or not a number. */
  gpatLcc: number | null
  steelLcc: number | null
}
