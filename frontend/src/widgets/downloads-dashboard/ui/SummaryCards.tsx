import type { DownloadSummary } from '@/entities/download'

import { formatBytes, formatDays, formatInteger } from '@/shared/lib'
import { Card } from '@/shared/ui'

function Stat({ label, value, hint }: { label: string; value: string; hint: string }) {
  return (
    <Card className="flex min-w-0 flex-col gap-1 p-4 md:flex-[1_1_200px]">
      <span className="text-xs leading-4 text-muted">{label}</span>
      <strong className="text-[28px] leading-8 font-semibold tabular-nums">{value}</strong>
      <span className="text-xs leading-4 text-muted">{hint}</span>
    </Card>
  )
}

export function SummaryCards({ summary }: { summary: DownloadSummary }) {
  return (
    <div
      className={[
        'grid grid-cols-2 gap-3 md:flex md:flex-wrap md:gap-4',
        // An odd card left alone in the last row spans the width instead of leaving a hole;
        // with an even count (four cards) nth-child(odd) never matches the last one.
        'max-md:[&>:last-child:nth-child(odd)]:col-span-2',
      ].join(' ')}
    >
      <Stat
        label="Всего скачиваний"
        value={formatInteger(summary.totalDownloads)}
        hint="за всё время"
      />
      <Stat
        label="Активных пользователей"
        value={formatInteger(summary.activeUsers)}
        hint="скачивали хотя бы раз"
      />
      <Stat
        label="Занято файлами"
        value={formatBytes(summary.storedBytes)}
        hint="файлы, срок которых не вышел"
      />
      <Stat
        label="Срок хранения файла"
        value={formatDays(summary.retentionDays)}
        hint="потом остаются параметры расчёта"
      />
    </div>
  )
}
