import { useEffect, useState, type ReactNode } from 'react'

import { useCalcResult } from '@/entities/calc-result'
import { useFormSchema, type FormSchema } from '@/entities/form-schema'
import { ExportButton } from '@/features/calc-export'
import { MatrixButton } from '@/features/matrix-open'
import { queryClient } from '@/shared/api'
import { useIsPhone } from '@/shared/lib'
import { Banner, Button, Card } from '@/shared/ui'
import { AppHeader } from '@/widgets/app-header'
import { CALC_FORM_ID, CalcForm, useCalcForm } from '@/widgets/calc-form'
import { CalcResult } from '@/widgets/calc-result'
import { MOBILE_BAR_BUTTON, MobileBar, mobilePaneProps, type MobileTab } from '@/widgets/mobile-bar'

import { GlossaryButton } from './GlossaryButton'

const MAIN = 'mx-auto flex w-full max-w-[1440px] flex-1 flex-wrap items-start gap-4 p-6 max-md:p-4'

type ShellProps = { aside?: ReactNode; footer?: ReactNode; children: ReactNode }

function Shell({ aside, footer, children }: ShellProps) {
  return (
    <div className="flex min-h-dvh flex-col">
      <AppHeader aside={aside} />
      <main className={MAIN}>
        <h1 className="sr-only">Калькулятор СЖЦ</h1>
        {children}
      </main>
      {footer}
    </div>
  )
}

function useSyncSchema(resultVersion: number | undefined, schemaVersion: number) {
  useEffect(() => {
    if (resultVersion !== undefined && resultVersion > schemaVersion) {
      void queryClient.invalidateQueries({ queryKey: ['form-schema'] })
    }
  }, [resultVersion, schemaVersion])
}

function DesktopActions({
  model,
  onProblem,
}: {
  model: ReturnType<typeof useCalcForm>
  onProblem: ReturnType<typeof useCalcForm>['showProblem']
}) {
  return (
    <Card>
      <Card.Body className="flex flex-col gap-4">
        {model.banner && <Banner>{model.banner}</Banner>}
        {/* oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- a fieldset would imply form grouping */}
        <div role="group" aria-label="Действия" className="flex flex-wrap gap-2">
          <MatrixButton />
          <GlossaryButton />
          <Button type="submit" form={CALC_FORM_ID} size="touch" disabled={model.pending}>
            Рассчитать
          </Button>
          <ExportButton
            getPayload={model.payload}
            onResult={model.showBanner}
            onProblem={onProblem}
          />
          <Button size="touch" onClick={model.reset}>
            Сбросить
          </Button>
        </div>
      </Card.Body>
    </Card>
  )
}

function Calculator({ schema, version }: { schema: FormSchema; version: number }) {
  const phone = useIsPhone()
  const [tab, setTab] = useState<MobileTab>('data')
  const model = useCalcForm(schema, version, {
    onCalculated: () => setTab('result'),
    onFieldError: () => setTab('data'),
  })
  const result = useCalcResult()
  useSyncSchema(result?.catalog_version, version)

  const exportPayload = () => {
    const payload = model.payload()
    if (!payload) {
      setTab('data')
    }
    return payload
  }
  const banner = model.banner && <Banner>{model.banner}</Banner>

  const bar = phone && (
    <MobileBar
      tab={tab}
      onTabChange={setTab}
      glossary={<GlossaryButton className={MOBILE_BAR_BUTTON} />}
      main={
        tab === 'data' ? (
          <Button
            type="submit"
            form={CALC_FORM_ID}
            size="touch"
            className={MOBILE_BAR_BUTTON}
            disabled={model.pending}
          >
            Рассчитать
          </Button>
        ) : (
          <ExportButton
            getPayload={exportPayload}
            onResult={model.showBanner}
            onProblem={model.showProblem}
            className={MOBILE_BAR_BUTTON}
          />
        )
      }
    />
  )

  return (
    <Shell aside={`Справочник версии ${version}`} footer={bar}>
      {phone && banner && <div className="w-full">{banner}</div>}
      <div {...mobilePaneProps('data', tab, phone)} className="min-w-0 flex-[2_1_560px]">
        <CalcForm model={model} />
        {phone && (
          <Button variant="link" onClick={model.reset} className="mt-4">
            Сбросить
          </Button>
        )}
      </div>
      <div
        {...mobilePaneProps('result', tab, phone)}
        className="flex min-w-0 flex-[1_1_440px] flex-col gap-4"
      >
        {!phone && <DesktopActions model={model} onProblem={model.showProblem} />}
        <CalcResult result={result} stale={model.stale} />
      </div>
    </Shell>
  )
}

export function CalculatorPage() {
  const schema = useFormSchema()
  if (schema.data) {
    return <Calculator schema={schema.data.schema} version={schema.data.version} />
  }
  return (
    <Shell>
      {schema.isError && <Banner>{schema.error.message}</Banner>}
      {schema.isPending && <output className="text-muted">Загрузка формы</output>}
    </Shell>
  )
}
