import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useForm, type UseFormReturn } from 'react-hook-form'

import type { ApiProblem, FieldStateDto } from '@/shared/api'

import { useCalcResult, type CalcResult } from '@/entities/calc-result'
import { groupFields, optionsFor, type FormSchema, type Payload } from '@/entities/form-schema'
import { useCalcReset } from '@/features/calc-reset'
import {
  buildRequest,
  storeResult,
  useCalculate,
  validateInput,
  type RawValues,
} from '@/features/calc-run'
import { SECTION_DURATION_S } from '@/shared/lib'

import { useCalendarSubsections } from './calendar-subsections'
import { showFormProblem } from './form-problem'
import { useTechnicalSubsections } from './technical-subsections'

export const CALC_FORM_ID = 'calc-form'

const OPEN_BY_DEFAULT = '1'
const SETTLE_MS = 30

function isResultStale(stale: boolean, result: CalcResult | undefined, version: number) {
  return stale || Boolean(result && result.catalog_version !== version)
}

function hasCurrentSchema(result: CalcResult | undefined, version: number) {
  return !result || result.catalog_version <= version
}

function visibleStates(
  result: CalcResult | undefined,
  version: number,
): Record<string, FieldStateDto> | undefined {
  if (!result || result.catalog_version >= version) {
    return result?.fields
  }
  const year = result.fields.p19
  return year ? { p19: year } : {}
}

function useDependentReset(form: UseFormReturn<RawValues>, schema: FormSchema, onEdit: () => void) {
  const { subscribe, setValue } = form
  useEffect(() => {
    return subscribe({
      formState: { values: true },
      callback: ({ values, name }) => {
        onEdit()
        for (const field of schema.fields) {
          const current = values[field.id]
          if (
            field.options_by?.depends_on === name &&
            current !== undefined &&
            !optionsFor(field, values, schema).includes(current)
          ) {
            setValue(field.id, undefined)
          }
        }
      },
    })
  }, [subscribe, setValue, schema, onEdit])
}

function useFocusTarget(focus: { id: string; wait: boolean } | null) {
  useEffect(() => {
    if (!focus) {
      return undefined
    }
    const go = () => {
      const target =
        document.getElementById(`f-${focus.id}`) ??
        document.getElementById(`f-${focus.id}-trigger`) ??
        document.getElementById(`f-${focus.id}-error`)
      const focusTarget =
        target instanceof HTMLInputElement && target.disabled
          ? document.getElementById(`f-${focus.id}-error`)
          : target
      focusTarget?.focus({ preventScroll: true })
      target?.scrollIntoView({ block: 'center' })
    }
    if (!focus.wait) {
      go()
      return undefined
    }
    // The opening section and its collapsing sibling still move the layout: scroll once it settles.
    const timer = setTimeout(go, SECTION_DURATION_S * 1000 + SETTLE_MS)
    return () => clearTimeout(timer)
  }, [focus])
}

type Section = ReturnType<typeof groupFields>[number]

function visibleSection(section: Section): Section {
  return {
    ...section,
    fields: section.fields.filter((field) => field.id !== 'p109' && field.id !== 'p122'),
  }
}

function restoreAllocation(
  form: UseFormReturn<RawValues>,
  schema: FormSchema,
  changed: Set<string>,
  id: 'p109' | 'p122',
) {
  const { clearErrors, getValues, setError, setValue } = form
  const duration = id === 'p109' ? 'p108' : 'p121'
  const field = schema.fields.find((item) => item.id === duration)
  const initial = field?.initial
  const selected = getValues(duration) ?? (typeof initial === 'string' ? initial : undefined)
  if (!selected || !field?.options.includes(selected)) {
    setError(id, { message: 'Выберите продолжительность строительства' })
    return false
  }
  changed.add(duration)
  setValue(duration, selected, { shouldDirty: true })
  clearErrors(id)
  return true
}

function useAllocation(form: UseFormReturn<RawValues>, schema: FormSchema, onEdit: () => void) {
  const changed = useRef(new Set<string>())
  const { clearErrors } = form
  const onFieldEdit = useCallback(
    (id: string) => {
      if (id === 'p108' || id === 'p121') {
        changed.current.add(id)
        clearErrors(id === 'p108' ? 'p109' : 'p122')
      }
      clearErrors(id)
    },
    [clearErrors],
  )
  const restore = (id: 'p109' | 'p122') => {
    if (restoreAllocation(form, schema, changed.current, id)) {
      onEdit()
    }
  }
  return { changed, onFieldEdit, restore }
}

function useEditState() {
  const [banner, setBanner] = useState<string | null>(null)
  const [stale, setStale] = useState(false)
  const edits = useRef(0)
  const onEdit = useCallback(() => {
    edits.current += 1
    setStale(true)
    setBanner(null)
  }, [])
  return { banner, setBanner, stale, setStale, edits, onEdit }
}

function needsFocusDelay(section: Section | undefined, open: string | null) {
  return section !== undefined && (section.id !== open || section.id === '2' || section.id === '5')
}

function useSectionReveal(
  schema: FormSchema,
  sections: Section[],
  open: string | null,
  actions: {
    setOpen: (id: string) => void
    resetSubsections: () => void
    revealSubsection: (id: string) => void
    revealCalendar: (id: string) => void
  },
) {
  const [focus, setFocus] = useState<{ id: string; wait: boolean } | null>(null)
  useFocusTarget(focus)

  return (ids: string[]) => {
    const first = schema.fields.find((f) => ids.includes(f.id))
    if (!first) {
      return
    }
    const section = sections.find((s) => s.group === first.group)
    if (section) {
      actions.setOpen(section.id)
    }
    if (section?.id === '2') {
      actions.revealSubsection(first.id)
    } else if (open === '2') {
      actions.resetSubsections()
    }
    if (section?.id === '5') {
      actions.revealCalendar(first.id)
    }
    setFocus({
      id: first.id,
      wait: needsFocusDelay(section, open),
    })
  }
}

function useSections(schema: FormSchema, sections: Section[], onFieldError?: () => void) {
  // One section at a time: opening another closes the current one.
  const [open, setOpen] = useState<string | null>(OPEN_BY_DEFAULT)
  const { openSubsections, resetSubsections, revealSubsection, toggleSubsection } =
    useTechnicalSubsections()
  const { openCalendar, revealCalendar, toggleCalendar } = useCalendarSubsections()
  const revealSection = useSectionReveal(schema, sections, open, {
    setOpen,
    resetSubsections,
    revealSubsection,
    revealCalendar,
  })
  const reveal = (ids: string[]) => {
    onFieldError?.()
    revealSection(ids)
  }

  const toggleSection = useCallback(
    (id: string, next: boolean) => {
      if (open === '2' && (id !== '2' || !next)) {
        resetSubsections()
      }
      setOpen((prev) => {
        if (next) {
          return id
        }
        return prev === id ? null : prev
      })
    },
    [open, resetSubsections],
  )

  return {
    open,
    openSubsections,
    openCalendar,
    reveal,
    toggleSection,
    toggleSubsection,
    toggleCalendar,
  }
}

export function useCalcForm(
  schema: FormSchema,
  version: number,
  actions?: { onCalculated: () => void; onFieldError: () => void },
) {
  const form = useForm<RawValues>({ defaultValues: {} })
  const { control, clearErrors, getValues, setError } = form
  const sections = useMemo(() => groupFields(schema).map(visibleSection), [schema])
  const result = useCalcResult()
  const calculate = useCalculate()
  const { reveal, ...sectionState } = useSections(schema, sections, actions?.onFieldError)
  const { banner, setBanner, stale, setStale, edits, onEdit } = useEditState()
  useDependentReset(form, schema, onEdit)
  const { changed, onFieldEdit, restore } = useAllocation(form, schema, onEdit)

  const showProblem = (problem: ApiProblem) =>
    showFormProblem(problem, form, schema, { reveal, setBanner })

  // The one place that turns form state into a request; null means field errors are shown.
  const payload = (): Payload | null => {
    setBanner(null)
    clearErrors()
    const raw = getValues()
    const errors = validateInput(schema, raw, changed.current)
    const invalid = Object.keys(errors)
    if (invalid.length === 0) {
      return buildRequest(schema, raw, changed.current)
    }
    for (const id of invalid) {
      setError(id, { message: errors[id] })
    }
    reveal(invalid)
    return null
  }

  const submit = () => {
    const request = payload()
    if (!request) {
      return
    }
    const sentAt = edits.current
    calculate.mutate(request, {
      onSuccess: (outcome) => {
        storeResult(outcome)
        if ('result' in outcome) {
          setStale(edits.current !== sentAt)
          actions?.onCalculated()
          return
        }
        showProblem(outcome.problem)
      },
    })
  }

  const reset = useCalcReset(() => {
    form.reset({})
    changed.current.clear()
    setBanner(null)
    setStale(false)
    calculate.reset()
  })

  return {
    control,
    schema,
    sections,
    states: visibleStates(result, version),
    schemaMatchesResult: hasCurrentSchema(result, version),
    version,
    ...sectionState,
    banner,
    stale: isResultStale(stale, result, version),
    showBanner: setBanner,
    showProblem,
    pending: calculate.isPending,
    payload,
    submit,
    reset,
    clearError: onFieldEdit,
    restoreAllocation: restore,
  }
}

export type CalcFormModel = ReturnType<typeof useCalcForm>
