import { fieldLabel, type FormField } from '@/entities/form-schema'

export function selectLabel(field: FormField) {
  if (field.id === 'p108') {
    return 'Продолжительность строительства ГПАТ, лет'
  }
  if (field.id === 'p121') {
    return 'Продолжительность строительства стального трубопровода, лет'
  }
  return fieldLabel(field)
}

function normalizeYear(id: string, selected: string | null) {
  if (id === 'p113' && selected !== null && /^\d+(?:\.0+)?$/.test(selected)) {
    return String(Number(selected))
  }
  return selected
}

export function selectValue(
  field: FormField,
  current: string | undefined,
  options: Array<{ value: string }>,
) {
  const initial = typeof field.initial === 'string' ? field.initial : null
  const fallback = field.mode === 'override' ? null : initial
  const selected = current ?? fallback
  const normalized = normalizeYear(field.id, selected)
  const value = options.some((option) => option.value === normalized) ? normalized : null
  const yearError =
    field.id === 'p113' && selected && value === null
      ? `Сохранённое значение: ${selected}. Выберите год от 1 до 35.`
      : undefined
  return { value, yearError }
}

export const sameDuration = (id: string, selected: string, current: string | null) =>
  (id === 'p108' || id === 'p121') && selected === current
