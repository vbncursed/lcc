import {
  describeResult,
  type CalcResult as Result,
  type ResultRow,
  type ResultView,
} from '@/entities/calc-result'
import { formatInteger, useIsPhone } from '@/shared/lib'
import { Card, ComparisonBars, DataTable } from '@/shared/ui'

const bold = (row: ResultRow, text: string) => (
  <span className={row.key === 'lcc' ? 'font-semibold' : undefined}>{text}</span>
)

const ShortDiff = () => (
  <abbr title="Разница" className="no-underline">
    <span aria-hidden="true">Разн.</span>
    <span className="sr-only">Разница</span>
  </abbr>
)

const columns = (phone: boolean) =>
  [
    { key: 'label', header: 'Показатель', render: (r: ResultRow) => bold(r, r.label) },
    { key: 'gpat', header: 'ГПАТ', align: 'end', render: (r: ResultRow) => bold(r, r.gpat) },
    { key: 'steel', header: 'Сталь', align: 'end', render: (r: ResultRow) => bold(r, r.steel) },
    {
      key: 'diff',
      header: phone ? <ShortDiff /> : 'Разница',
      align: 'end',
      render: (r: ResultRow) => bold(r, r.diff),
    },
  ] as const

function savingsSentence({
  gpatLcc,
  steelLcc,
  savingsPercent: percent,
}: ResultView): string | null {
  if (gpatLcc === null || steelLcc === null || percent === null) {
    return null
  }
  const delta = gpatLcc - steelLcc
  if (Math.round(delta) === 0) {
    return null
  }
  const share = Math.abs(percent).toFixed(1).replace('.', ',')
  const verdict = delta < 0 ? 'дешевле' : 'дороже'
  return `ГПАТ ${verdict} стали на ${formatInteger(Math.abs(delta))}, это ${share} %.`
}

export function CalcResult({ result, stale }: { result?: Result; stale?: boolean }) {
  const phone = useIsPhone()
  if (!result) {
    return (
      <Card>
        <Card.Head tone="deep">Результат расчёта</Card.Head>
        <Card.Body className="text-sm text-muted">
          Нажмите «Рассчитать», чтобы увидеть результат
        </Card.Body>
      </Card>
    )
  }
  const view = describeResult(result)
  const sentence = savingsSentence(view)
  const bars = [
    { label: 'ГПАТ', value: view.gpatLcc, tone: 'accent' as const },
    { label: 'Сталь', value: view.steelLcc, tone: 'muted' as const },
  ].flatMap(({ value, ...bar }) => (value === null ? [] : [{ ...bar, value }]))

  return (
    <div
      key={`${result.gpat?.lcc}|${result.steel?.lcc}|${result.catalog_version}`}
      data-result
      className="flex animate-result-in flex-col gap-4"
    >
      <Card>
        <Card.Head tone="deep">Результат расчёта</Card.Head>
        {stale && (
          <p className="px-4 py-3 text-xs leading-4 text-muted">
            Значения изменены. Нажмите «Рассчитать», чтобы обновить результат.
          </p>
        )}
        <DataTable
          caption="Результат расчёта"
          columns={columns(phone)}
          rows={view.rows}
          rowKey={(r) => r.key}
          selectedKey="lcc"
        />
        <Card.Body className="text-xs leading-4 text-muted">
          Разница = ГПАТ − сталь. Расчёт по версии справочника {result.catalog_version}.
        </Card.Body>
      </Card>
      {bars.length > 0 && (
        <Card>
          <Card.Head align="start">Сравнение СЖЦ</Card.Head>
          <Card.Body className="flex flex-col gap-3">
            <ComparisonBars items={bars} />
            {sentence && <p className="text-sm leading-5 text-text">{sentence}</p>}
          </Card.Body>
        </Card>
      )}
    </div>
  )
}
