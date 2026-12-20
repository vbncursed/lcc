import type { DownloadSummary } from '@/entities/download'

import { formatInteger } from '@/shared/lib'
import { Card } from '@/shared/ui'

import { axisTop } from '../model/chart-axis'

const STEPS = 2

const dayLabel = (date: string) =>
  new Intl.DateTimeFormat('ru-RU', { day: 'numeric', month: 'short', timeZone: 'UTC' })
    .format(new Date(`${date}T00:00:00Z`))
    .replace('.', '')

export function DaysChart({ summary }: { summary: DownloadSummary }) {
  const days = summary.perDay
  const counts = days.map((d) => d.count)
  const max = Math.max(0, ...counts)
  const top = axisTop(max)
  const first = days[0]
  const last = days.at(-1)
  const middle = days[Math.floor(days.length / 2)]
  const label = `Скачивания по дням за последние ${days.length} дней: от ${formatInteger(
    Math.min(...counts, max),
  )} до ${formatInteger(max)} в день, всего ${formatInteger(summary.totalDownloads)} за всё время`
  return (
    <Card className="flex min-w-0 flex-col md:flex-[2_1_480px]">
      <Card.Head tone="deep" align="start" aside={`последние ${days.length} дней`}>
        Скачивания по дням
      </Card.Head>
      <Card.Body className="flex flex-1 flex-col">
        <div
          // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- a div chart has no img equivalent
          role="img"
          aria-label={label}
          className="grid flex-1 grid-cols-[28px_minmax(0,1fr)] grid-rows-[minmax(0,1fr)_auto] gap-x-2"
        >
          <div
            aria-hidden="true"
            className="flex min-h-40 flex-col justify-between text-right text-xs leading-4 text-muted md:min-h-55"
          >
            <span>{formatInteger(top)}</span>
            <span>{formatInteger(top / STEPS)}</span>
            <span>0</span>
          </div>
          <div
            aria-hidden="true"
            className="flex min-h-40 items-end gap-0.5 border-b border-border bg-[linear-gradient(var(--border)_1px,transparent_1px)] bg-[length:100%_50%] md:min-h-55 md:gap-1"
          >
            {days.map((d) => (
              <div
                key={d.date}
                title={`${dayLabel(d.date)}: ${d.count}`}
                className="min-w-0 flex-1 rounded-t-[3px] bg-accent"
                style={{ height: `${(d.count / top) * 100}%` }}
              />
            ))}
          </div>
          <span />
          <div
            aria-hidden="true"
            className="flex justify-between pt-1 text-xs leading-4 text-muted"
          >
            <span>{first && dayLabel(first.date)}</span>
            <span>{middle && dayLabel(middle.date)}</span>
            <span>{last && dayLabel(last.date)}</span>
          </div>
        </div>
        <table className="sr-only">
          <caption>Скачивания по дням</caption>
          <thead>
            <tr>
              <th scope="col">Дата</th>
              <th scope="col">Скачиваний</th>
            </tr>
          </thead>
          <tbody>
            {days.map((d) => (
              <tr key={d.date}>
                <td>{dayLabel(d.date)}</td>
                <td>{formatInteger(d.count)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card.Body>
    </Card>
  )
}
