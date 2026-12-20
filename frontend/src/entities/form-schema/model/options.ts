import type { FieldValues, FormField, FormSchema } from './types'

export function optionsFor(field: FormField, values: FieldValues, schema: FormSchema): string[] {
  const dependency = field.options_by
  if (!dependency) {
    return field.options
  }
  const typed = values[dependency.depends_on]
  const initial = schema.fields.find((f) => f.id === dependency.depends_on)?.initial
  const parent = typeof typed === 'string' ? typed : initial
  return typeof parent === 'string' && Object.hasOwn(dependency.map, parent)
    ? (dependency.map[parent] ?? [])
    : []
}
