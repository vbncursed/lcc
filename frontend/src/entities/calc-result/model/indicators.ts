import type { IndicatorKey } from './types'

export const INDICATORS: ReadonlyArray<{ key: IndicatorKey; label: string }> = [
  { key: 'capex', label: 'CAPEX' },
  { key: 'capex_smr', label: 'в том числе СМР' },
  { key: 'capex_mtr', label: 'в том числе МТР' },
  { key: 'opex', label: 'OPEX' },
  { key: 'other_expenses', label: 'Прочие расходы' },
  { key: 'other_income', label: 'Прочие доходы' },
  { key: 'taxes', label: 'Налоги' },
  { key: 'profit_payments', label: 'Платежи из прибыли' },
  { key: 'lcc', label: 'СЖЦ' },
  { key: 'lcc_d', label: 'СЖЦ дисконтированная' },
]
