import type { UseFormReturn } from 'react-hook-form'

import type { FormSchema } from '@/entities/form-schema'
import type { ApiProblem } from '@/shared/api'

import {
  demolitionControl,
  isVisibleField,
  mapCalcError,
  type RawValues,
} from '@/features/calc-run'

export function showFormProblem(
  problem: ApiProblem,
  form: UseFormReturn<RawValues>,
  schema: FormSchema,
  actions: { reveal: (ids: string[]) => void; setBanner: (message: string | null) => void },
) {
  const id = problem.field
  if (!id || !schema.fields.some((field) => field.id === id)) {
    const failure = mapCalcError(problem)
    actions.setBanner('banner' in failure ? failure.banner : failure.message)
    return
  }
  const target = isVisibleField(id, schema, form.getValues()) ? id : (demolitionControl(id) ?? id)
  actions.setBanner(null)
  form.setError(target, { message: problem.message })
  actions.reveal([target])
}
