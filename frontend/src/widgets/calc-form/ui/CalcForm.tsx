import { useFormState, useWatch } from 'react-hook-form'

import { isVisibleField } from '@/features/calc-run'
import { Button, SectionAccordion } from '@/shared/ui'

import { groupCalendarFields } from '../model/calendar-subsections'
import { groupTechnicalFields } from '../model/technical-subsections'
import { CALC_FORM_ID, type CalcFormModel } from '../model/use-calc-form'
import { useCostHint } from '../model/use-cost-hint'
import { FieldControl } from './FieldControl'

const plural = new Intl.PluralRules('ru')
const FIELD_WORDS: Partial<Record<Intl.LDMLPluralRule, string>> = { one: 'поле', few: 'поля' }
const countLabel = (n: number) => `${n} ${FIELD_WORDS[plural.select(n)] ?? 'полей'}`

function AllocationErrors({ model, id }: { model: CalcFormModel; id: 'p109' | 'p122' }) {
  const { errors } = useFormState({ control: model.control, name: ['p109', 'p122'] })
  const error = errors[id]?.message
  if (!error) {
    return null
  }
  const pipe = id === 'p109' ? 'ПАТ' : 'стального трубопровода'
  return (
    <div id={`f-${id}-error`} tabIndex={-1} role="alert" className="mb-3 text-sm text-error">
      <p>
        Распределение затрат {pipe}: {error}
      </p>
      <Button type="button" variant="link" onClick={() => model.restoreAllocation(id)}>
        Восстановить распределение по сроку строительства
      </Button>
    </div>
  )
}

function Fields({
  model,
  fields,
  costHint,
}: {
  model: CalcFormModel
  fields: CalcFormModel['sections'][number]['fields']
  costHint?: string
}) {
  return (
    <div className="grid grid-cols-[repeat(auto-fit,minmax(min(240px,100%),1fr))] gap-4 [&>*]:contents [&>*>*]:row-span-3 [&>*>*]:grid [&>*>*]:grid-cols-[minmax(0,1fr)] [&>*>*]:grid-rows-subgrid [&>*>*]:gap-y-1 [&>*>*>*]:min-w-0">
      {fields.map((field) => (
        <FieldControl
          key={field.id}
          field={field}
          schema={model.schema}
          control={model.control}
          state={model.states?.[field.id]}
          mediumState={model.states?.p22}
          schemaMatchesResult={model.schemaMatchesResult}
          resultIsStale={field.id === 'p75' && model.stale}
          backgroundHint={field.id === 'p75' ? costHint : undefined}
          onEdit={model.clearError}
        />
      ))}
    </div>
  )
}

function TechnicalFields({
  model,
  fields,
}: {
  model: CalcFormModel
  fields: CalcFormModel['sections'][number]['fields']
}) {
  return (
    <div className="flex flex-col gap-3">
      {groupTechnicalFields(fields).map((group) => {
        const expanded = model.openSubsections.includes(group.title)
        return (
          <section key={group.title} className="rounded-card border border-border">
            <h4>
              <button
                type="button"
                aria-expanded={expanded}
                onClick={() => model.toggleSubsection(group.title)}
                className="flex min-h-11 w-full items-center justify-between gap-3 px-4 py-3 text-left text-sm font-semibold text-button-text focus-visible:outline-2 focus-visible:outline-field-border-active"
              >
                {group.title}
                <span aria-hidden="true">{expanded ? '−' : '+'}</span>
              </button>
            </h4>
            <div hidden={!expanded} className="p-4 pt-0">
              <Fields model={model} fields={group.fields} />
            </div>
          </section>
        )
      })}
    </div>
  )
}

function CalendarFields({
  model,
  fields,
}: {
  model: CalcFormModel
  fields: CalcFormModel['sections'][number]['fields']
}) {
  const values = useWatch({ control: model.control })
  return (
    <div className="flex flex-col gap-3">
      {groupCalendarFields(fields).map((group) => {
        const expanded = model.openCalendar.includes(group.title)
        const allocations: Partial<Record<string, 'p109' | 'p122'>> = {
          'Настройки ПАТ': 'p109',
          'Настройки стали': 'p122',
        }
        const allocation = allocations[group.title]
        return (
          <section key={group.title} className="rounded-card border border-border">
            <h4>
              <button
                type="button"
                aria-expanded={expanded}
                onClick={() => model.toggleCalendar(group.title)}
                className="flex min-h-11 w-full items-center justify-between gap-3 px-4 py-3 text-left text-sm font-semibold text-button-text focus-visible:outline-2 focus-visible:outline-field-border-active"
              >
                {group.title}
                <span aria-hidden="true">{expanded ? '−' : '+'}</span>
              </button>
            </h4>
            <div hidden={!expanded} className="p-4 pt-0">
              {allocation && <AllocationErrors model={model} id={allocation} />}
              <Fields
                model={model}
                fields={group.fields.filter((field) =>
                  isVisibleField(field.id, model.schema, values),
                )}
              />
            </div>
          </section>
        )
      })}
    </div>
  )
}

export function CalcForm({ model }: { model: CalcFormModel }) {
  const { schema, sections, open, toggleSection } = model
  const costHint = useCostHint(model.control, schema, model.version, open === '3')
  return (
    <form
      id={CALC_FORM_ID}
      noValidate
      onSubmit={(e) => {
        e.preventDefault()
        model.submit()
      }}
      className="flex flex-col gap-4"
    >
      {schema.fields.some((field) => field.number_format === 'unknown') && (
        <output className="text-sm text-muted">
          Формат некоторых числовых полей недоступен для этой версии расчёта. Значения показаны без
          преобразования.
        </output>
      )}
      {sections.map((section) => (
        <SectionAccordion
          key={section.id}
          title={`${section.id}. ${section.title}`}
          count={countLabel(section.fields.length)}
          open={open === section.id}
          onOpenChange={(next) => toggleSection(section.id, next)}
        >
          {section.id === '2' && <TechnicalFields model={model} fields={section.fields} />}
          {section.id === '5' && <CalendarFields model={model} fields={section.fields} />}
          {section.id !== '2' && section.id !== '5' && (
            <Fields model={model} fields={section.fields} costHint={costHint} />
          )}
        </SectionAccordion>
      ))}
    </form>
  )
}
