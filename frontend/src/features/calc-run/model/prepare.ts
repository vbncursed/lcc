import {
  buildPayload,
  findIncompleteSeries,
  isNumericInput,
  SERIES_LENGTH,
  stripSpaces,
  type FormSchema,
  type Payload,
} from '@/entities/form-schema'

import { isVisibleField } from './demolition'

export type RawValues = Readonly<Record<string, string | undefined>>
export const NUMBER_ERROR = 'Введите число'
const SERIES_HINT = 'десятичная точка — точка'
export const SERIES_ERROR = `Введите ${SERIES_LENGTH} значений через запятую, ${SERIES_HINT}`
const SERIES_NUMBER_ERROR = 'Значения должны быть числами'

const toCells = (text: string) => text.split(',').map((cell) => cell.trim())

function parse(schema: FormSchema, raw: RawValues) {
  const values: Record<string, string | string[]> = {}
  const touched = new Set<string>()
  for (const field of schema.fields) {
    const text = raw[field.id]
    if (
      field.id === 'p88' ||
      !isVisibleField(field.id, schema, raw) ||
      text === undefined ||
      text.trim() === ''
    ) {
      continue
    }
    touched.add(field.id)
    values[field.id] = field.mode === 'series' ? toCells(text) : text
  }
  return { values, touched }
}

type Field = FormSchema['fields'][number]

const isNumberInput = (field: Field) => field.mode !== 'reference' && field.kind === 'number'
const DURATIONS = { p109: 'p108', p122: 'p121' } as const
const ALLOCATIONS = ['p109', 'p122'] as const

function parseYears(duration: string) {
  const years = Number(/^\d+/.exec(duration)?.[0])
  return Number.isInteger(years) && years >= 1 && years <= SERIES_LENGTH ? years : undefined
}

function durationYears(
  schema: FormSchema,
  raw: RawValues,
  series: keyof typeof DURATIONS,
  changed?: ReadonlySet<string>,
) {
  const id = DURATIONS[series]
  const duration = raw[id]
  const field = schema.fields.find((item) => item.id === id)
  if ((changed && !changed.has(id)) || !duration || !field?.options.includes(duration)) {
    return undefined
  }
  return parseYears(duration)
}

function allocation(years: number): string[] {
  const fraction = String(Number((1 / years).toPrecision(15)))
  return Array.from({ length: SERIES_LENGTH }, (_, index) => (index < years ? fraction : '0'))
}

const isAllocation = (id: string): id is keyof typeof DURATIONS => Object.hasOwn(DURATIONS, id)

function numberError(field: Field, value: string | string[]): string | undefined {
  const cells = typeof value === 'string' ? [value.trim()] : value
  if (cells.every((cell) => cell === '' || isNumericInput(cell))) {
    if (['p48', 'p50', 'p52'].includes(field.id) && cells.some((cell) => /[.,]/.test(cell))) {
      return 'Введите целое число'
    }
    return !isAllocation(field.id) && cells.some((cell) => /[.,]\d{3,}$/.test(stripSpaces(cell)))
      ? 'Введите не более двух знаков после запятой'
      : undefined
  }
  return field.mode === 'series' ? SERIES_NUMBER_ERROR : NUMBER_ERROR
}

function numberErrors(
  schema: FormSchema,
  raw: RawValues,
  values: Record<string, string | string[]>,
  changed?: ReadonlySet<string>,
) {
  const errors: Record<string, string> = {}
  for (const field of schema.fields) {
    // A field has a value exactly when it was touched.
    const value = values[field.id]
    if (isAllocation(field.id) && durationYears(schema, raw, field.id, changed) !== undefined) {
      continue
    }
    const error =
      value !== undefined && isNumberInput(field) ? numberError(field, value) : undefined
    if (error) {
      errors[field.id] = error
    }
  }
  return errors
}

function emptyAllocationErrors(schema: FormSchema, raw: RawValues, changed?: ReadonlySet<string>) {
  const errors: Record<string, string> = {}
  for (const id of ALLOCATIONS) {
    const text = raw[id]
    if (
      text !== undefined &&
      text.trim() === '' &&
      durationYears(schema, raw, id, changed) === undefined
    ) {
      errors[id] = SERIES_ERROR
    }
  }
  return errors
}

function seriesErrors(schema: FormSchema, raw: RawValues, changed?: ReadonlySet<string>) {
  const { values, touched } = parse(schema, raw)
  const errors = emptyAllocationErrors(schema, raw, changed)
  for (const id of findIncompleteSeries(schema, values, touched)) {
    if (!isAllocation(id) || durationYears(schema, raw, id, changed) === undefined) {
      errors[id] = SERIES_ERROR
    }
  }
  return errors
}

function validYear(selected: string, options: string[]) {
  return /^\d+(?:\.0+)?$/.test(selected) && options.includes(String(Number(selected)))
}

function yearError(schema: FormSchema, raw: RawValues) {
  if (!isVisibleField('p113', schema, raw)) {
    return undefined
  }
  const year = schema.fields.find((field) => field.id === 'p113')
  const selected = raw.p113 ?? (typeof year?.initial === 'string' ? year.initial : undefined)
  if (year?.kind === 'select' && selected && !validYear(selected, year.options)) {
    return `Сохранённое значение: ${selected}. Выберите год от 1 до 35.`
  }
  return undefined
}

export function validateInput(
  schema: FormSchema,
  raw: RawValues,
  changed?: ReadonlySet<string>,
): Record<string, string> {
  const { values } = parse(schema, raw)
  const errors = {
    ...numberErrors(schema, raw, values, changed),
    ...seriesErrors(schema, raw, changed),
  }
  const error = yearError(schema, raw)
  if (error) {
    errors.p113 = error
  }
  return errors
}

export function buildRequest(
  schema: FormSchema,
  raw: RawValues,
  changed?: ReadonlySet<string>,
): Payload {
  const { values, touched } = parse(schema, raw)
  const payload = buildPayload(schema, values, touched)
  for (const id of ALLOCATIONS) {
    const years = durationYears(schema, raw, id, changed)
    if (years !== undefined && schema.fields.some((field) => field.id === id)) {
      payload[id] = allocation(years)
    }
  }
  return payload
}
