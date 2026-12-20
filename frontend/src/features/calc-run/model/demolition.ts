import type { FormSchema } from '@/entities/form-schema'

import type { RawValues } from './prepare'

const CONTROLS: Record<string, string> = {
  p113: 'p112',
  p114: 'p112',
  p115: 'p112',
  p116: 'p112',
  p117: 'p112',
  p126: 'p125',
}

export function demolitionControl(id: string): string | undefined {
  return CONTROLS[id]
}

export function isVisibleField(id: string, schema: FormSchema, raw: RawValues): boolean {
  const control = demolitionControl(id)
  if (!control) {
    return true
  }
  const initial = schema.fields.find((field) => field.id === control)?.initial
  return (raw[control] ?? initial) === 'Да'
}
