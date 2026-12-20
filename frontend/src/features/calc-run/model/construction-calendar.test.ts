import { describe, expect, it } from 'vitest'

import type { FormSchema } from '@/entities/form-schema'

import { buildRequest, validateInput } from './prepare'

const common = {
  advanced: false,
  derived: false,
  group: '',
  hint: '',
  label: '',
  row: 0,
  subgroup: '',
}
const durations = ['1 год или менее', '2 года', '3 года', '7 лет', '10 лет']
const schema: FormSchema = {
  schema_version: 1,
  fields: [
    { ...common, id: 'p108', mode: 'input', kind: 'select', options: durations },
    {
      ...common,
      id: 'p109',
      mode: 'series',
      kind: 'number',
      options: [],
      number_format: 'percent',
    },
    { ...common, id: 'p121', mode: 'input', kind: 'select', options: durations },
    {
      ...common,
      id: 'p122',
      mode: 'series',
      kind: 'number',
      options: [],
      number_format: 'percent',
    },
  ],
}

describe('construction allocation', () => {
  it.each([
    ['1 год или менее', '1', 1],
    ['2 года', '0.5', 2],
    ['3 года', '0.333333333333333', 3],
    ['7 лет', '0.142857142857143', 7],
    ['10 лет', '0.1', 10],
  ])('sends exact proportions for %s', (duration, fraction, years) => {
    const result = buildRequest(schema, { p108: duration })
    expect(result.p109).toEqual(Array.from({ length: 10 }, (_, i) => (i < years ? fraction : '0')))
    expect(result.p122).toBeUndefined()
    expect(validateInput(schema, { p108: duration })).toEqual({})
  })

  it('preserves an existing manual second series while the first duration changes', () => {
    const raw = { p108: '3 года', p122: '40, 60, 0, 0, 0, 0, 0, 0, 0, 0' }
    expect(buildRequest(schema, raw).p122).toEqual([
      '0.4',
      '0.6',
      '0',
      '0',
      '0',
      '0',
      '0',
      '0',
      '0',
      '0',
    ])
  })

  it('preserves both saved manual rows until the corresponding duration is edited', () => {
    const raw = {
      p108: '3 года',
      p109: '10, 20, 70, 0, 0, 0, 0, 0, 0, 0',
      p121: '2 года',
      p122: '40, 60, 0, 0, 0, 0, 0, 0, 0, 0',
    }
    const unchanged = buildRequest(schema, raw, new Set())
    expect(unchanged.p109).toEqual(['0.1', '0.2', '0.7', '0', '0', '0', '0', '0', '0', '0'])
    expect(unchanged.p122).toEqual(['0.4', '0.6', '0', '0', '0', '0', '0', '0', '0', '0'])
    const edited = buildRequest(schema, raw, new Set(['p108']))
    expect(edited.p109?.[0]).toEqual('0.333333333333333')
    expect(edited.p122).toEqual(unchanged.p122)
  })

  it('accepts historical precise hidden rows but still flags incomplete ones', () => {
    expect(
      validateInput(schema, {
        p109: '33.3333333333333, 33.3333333333333, 33.3333333333333, 0, 0, 0, 0, 0, 0, 0',
      }),
    ).toEqual({})
    expect(validateInput(schema, { p109: '33, 33' }).p109).toBeDefined()
  })
})

describe('demolition fields', () => {
  const demolitionSchema: FormSchema = {
    ...schema,
    fields: [
      ...schema.fields,
      {
        ...common,
        id: 'p112',
        mode: 'input',
        kind: 'select',
        options: ['Да', 'Нет'],
        initial: 'Нет',
      },
      { ...common, id: 'p113', mode: 'input', kind: 'select', options: ['1', '35'], initial: '36' },
      ...['p114', 'p115', 'p116', 'p117', 'p126'].map((id) =>
        Object.assign({}, common, {
          id,
          mode: 'input' as const,
          kind: 'number' as const,
          options: [],
        }),
      ),
      {
        ...common,
        id: 'p125',
        mode: 'input',
        kind: 'select',
        options: ['Да', 'Нет'],
        initial: 'Нет',
      },
    ],
  }

  it('omits and does not validate inactive fields, including the initial year', () => {
    const raw = { p114: 'bad', p115: '4', p116: '5', p117: '6', p126: 'bad' }
    expect(validateInput(demolitionSchema, raw)).toEqual({})
    expect(buildRequest(demolitionSchema, raw)).toEqual({})
  })

  it('validates and sends active fields using the selected or initial switch value', () => {
    const raw = { p112: 'Да', p125: 'Да', p114: 'bad', p126: 'bad' }
    expect(validateInput(demolitionSchema, raw)).toHaveProperty('p113')
    expect(validateInput(demolitionSchema, raw)).toHaveProperty('p114')
    expect(validateInput(demolitionSchema, raw)).toHaveProperty('p126')
    const valid = { p112: 'Да', p125: 'Да', p113: '35', p114: '4', p126: '6' }
    expect(buildRequest(demolitionSchema, valid)).toMatchObject(valid)
    const yesSchema = structuredClone(demolitionSchema)
    const selector = yesSchema.fields.find((field) => field.id === 'p112')!
    selector.initial = 'Да'
    expect(validateInput(yesSchema, {})).toHaveProperty('p113')
  })
})
