import type { ApiProblem } from '@/shared/api'

export const IMPOSSIBLE_MESSAGE =
  'Расчёт невозможен для этих данных. Проверьте значения и повторите.'

export type CalcFailure = { banner: string } | { field: string; message: string }

export function mapCalcError(problem: ApiProblem): CalcFailure {
  if (problem.status === 422) {
    return { banner: IMPOSSIBLE_MESSAGE }
  }
  if (problem.status === 400 && problem.field) {
    return { field: problem.field, message: problem.message }
  }
  return { banner: problem.message }
}
