import { memo, useRef, useState } from 'react'
import { Controller, useFormState, useWatch, type Control } from 'react-hook-form'

import type { FormField, FormSchema } from '@/entities/form-schema'
import type { RawValues } from '@/features/calc-run'
import type { FieldStateDto } from '@/shared/api'

import { displayField, fieldLabel, optionsFor } from '@/entities/form-schema'
import { Dropdown, TextField } from '@/shared/ui'

import { editedValue, formatInput, maskInput } from './numeric-input'
import { ReferenceTextField } from './ReferenceTextField'
import { sameDuration, selectLabel, selectValue } from './select-field'

type Props = {
  field: FormField
  schema: FormSchema
  control: Control<RawValues>
  state: (FieldStateDto & { hint?: string | null }) | undefined
  mediumState: FieldStateDto | undefined
  schemaMatchesResult: boolean
  resultIsStale: boolean
  backgroundHint: string | undefined
  onEdit: (id: string) => void
}

type InnerProps = Props & { id: string }

const DEFAULT_PLACEHOLDER = 'по умолчанию'
const REFERENCE_NOTE = 'Из справочника'
const YES_NO_FIELDS = new Set([
  'p31',
  'p39',
  'p44',
  'p112',
  'p125',
  'p130',
  'p131',
  'p132',
  'p133',
  'p134',
  'p135',
])

const defaultHint = (field: FormField, state: FieldStateDto | undefined) =>
  (state?.default ?? (YES_NO_FIELDS.has(field.id) ? field.initial : null))
    ? `${DEFAULT_PLACEHOLDER}: ${displayField(field, state?.default ?? field.initial)}`
    : DEFAULT_PLACEHOLDER

const SERIES_FORMAT = 'Десять значений через запятую, десятичная точка — точка'

const inputHint = (field: FormField) =>
  field.mode === 'series'
    ? [field.hint, SERIES_FORMAT].filter(Boolean).join('. ')
    : field.hint || undefined

function useDependency(
  parentId: string | undefined,
  field: FormField,
  schema: FormSchema,
  control: Control<RawValues>,
) {
  const parent = useWatch({ control, name: parentId ?? field.id, disabled: !parentId })
  const initial = schema.fields.find((item) => item.id === parentId)?.initial
  return [typeof parent === 'string' ? parent : initial, parent] as const
}

function mappedValue(map: Record<string, string>, selected: unknown) {
  return typeof selected === 'string' && Object.hasOwn(map, selected)
    ? (map[selected] ?? null)
    : null
}

function dependentHint(field: FormField, selected: unknown, schemaMatchesResult: boolean) {
  const dependency = field.hint_by
  if (!dependency) {
    return field.hint
  }
  if (!schemaMatchesResult) {
    return ''
  }
  return mappedValue(dependency.map, selected) ?? ''
}

function referenceValue(props: Props, selected: unknown, legacyMedium: boolean) {
  const { field, state, mediumState, schemaMatchesResult } = props
  if (field.value_by && schemaMatchesResult) {
    return mappedValue(field.value_by.map, selected)
  }
  if (legacyMedium && (typeof selected !== 'string' || selected !== mediumState?.effective)) {
    return null
  }
  return state?.effective ?? field.initial
}

function ReferenceField({
  field,
  control,
  id,
  value,
}: InnerProps & { value: string | string[] | null | undefined }) {
  const { errors } = useFormState({ control, name: field.id })
  return (
    <ReferenceTextField
      id={id}
      label={fieldLabel(field)}
      hint={[field.id === 'p88' ? null : REFERENCE_NOTE, field.hint].filter(Boolean).join('. ')}
      error={errors[field.id]?.message}
      disabled={field.id === 'p19' || field.id === 'p88'}
      value={displayField(field, value)}
      className="bg-zebra text-muted"
    />
  )
}

function SelectField({ field, schema, control, state, onEdit, id }: InnerProps) {
  const parent = field.options_by?.depends_on ?? field.id
  const parentValue = useWatch({ control, name: parent })
  const options = optionsFor(field, { [parent]: parentValue }, schema).map((value) => ({
    value,
    label: displayField(field, value),
  }))
  return (
    <Controller
      control={control}
      name={field.id}
      render={({ field: rhf, fieldState }) => {
        const { value, yearError } = selectValue(field, rhf.value, options)
        return (
          <Dropdown
            id={id}
            label={selectLabel(field)}
            value={value}
            options={options}
            placeholder={field.mode === 'override' ? defaultHint(field, state) : undefined}
            hint={field.hint || undefined}
            error={fieldState.error?.message ?? yearError}
            onChange={(v) => {
              if (sameDuration(field.id, v, value)) {
                return
              }
              rhf.onChange(v)
              onEdit(field.id)
            }}
          />
        )
      }}
    />
  )
}

function InputField({ field, control, state, onEdit, id }: InnerProps) {
  const [focused, setFocused] = useState(false)
  const previousValue = useRef('')
  const initial =
    field.initial === null || field.initial === undefined
      ? undefined
      : displayField(field, field.initial)
  const placeholder = field.mode === 'override' ? defaultHint(field, state) : initial
  return (
    <Controller
      control={control}
      name={field.id}
      render={({ field: rhf, fieldState }) => (
        <TextField
          id={id}
          label={fieldLabel(field)}
          value={focused ? maskInput(field, rhf.value ?? '') : formatInput(field, rhf.value ?? '')}
          placeholder={placeholder}
          inputMode={field.kind === 'number' && field.mode !== 'series' ? 'decimal' : undefined}
          hint={inputHint(field)}
          error={fieldState.error?.message}
          onFocus={(event) => {
            previousValue.current = maskInput(field, event.currentTarget.value)
            setFocused(true)
          }}
          onBlur={() => {
            setFocused(false)
            rhf.onBlur()
          }}
          onChange={(e) => {
            const value = editedValue(field, e, previousValue.current)
            previousValue.current = value
            rhf.onChange(value)
            onEdit(field.id)
          }}
        />
      )}
    />
  )
}

function currentHint(props: Props, selected: unknown) {
  if (props.field.id === 'p75') {
    const fallback =
      'hint_static' in props.field && props.field.hint_static === true ? props.field.hint : ''
    return (!props.resultIsStale && props.state?.hint) || props.backgroundHint || fallback
  }
  return dependentHint(props.field, selected, props.schemaMatchesResult)
}

export const FieldControl = memo(function FieldControl(props: Props) {
  const { field, schema, control } = props
  const [hintParent] = useDependency(field.hint_by?.depends_on, field, schema, control)
  const legacyMedium = field.mode === 'reference' && (field.id === 'p23' || field.id === 'p24')
  const valueDependency = field.value_by?.depends_on ?? (legacyMedium ? 'p22' : undefined)
  const [selected] = useDependency(valueDependency, field, schema, control)
  const currentValue = referenceValue(props, selected, legacyMedium)
  const rawHint = currentHint(props, hintParent)
  const hint = field.id === 'p31' ? rawHint.replace(/ ?\(автозимник\)/, '') : rawHint
  const shown = YES_NO_FIELDS.has(field.id)
    ? { ...field, kind: 'select' as const, options: ['Да', 'Нет'] }
    : field
  const inner = { ...props, field: { ...shown, hint }, id: `f-${field.id}` }
  return (
    <div>
      <FieldView {...inner} currentValue={currentValue} />
    </div>
  )
})

function FieldView(props: InnerProps & { currentValue: string | string[] | null | undefined }) {
  const { field, currentValue } = props
  if (field.id === 'p88') {
    return <ReferenceField {...props} value="Без учета ДТ" />
  }
  if (field.mode === 'reference') {
    return <ReferenceField {...props} value={currentValue} />
  }
  return field.kind === 'select' ? <SelectField {...props} /> : <InputField {...props} />
}
