import { useDownloadSummary } from '@/entities/download'
import { isRetryable } from '@/entities/user'
import { Banner } from '@/shared/ui'

import { DaysChart } from './DaysChart'
import { Journal } from './Journal'
import { SummaryCards } from './SummaryCards'
import { TopUsers } from './TopUsers'

function SummarySkeleton() {
  return (
    <output className="flex flex-col gap-2.5 text-sm text-muted">
      Загружаем статистику…
      <span className="flex gap-3">
        <span className="h-16 flex-1 rounded-control bg-header-columns" />
        <span className="h-16 flex-1 rounded-control bg-header-columns" />
        <span className="h-16 flex-1 rounded-control bg-header-columns" />
      </span>
      <span className="h-30 w-full rounded-control bg-header-columns" />
    </output>
  )
}

export function DownloadsDashboard() {
  const { data, error, isPending, refetch } = useDownloadSummary()
  return (
    <div className="flex flex-col gap-3 md:gap-4">
      {isPending && <SummarySkeleton />}
      {error && (
        <Banner onRetry={isRetryable(error) ? () => void refetch() : undefined}>
          {error.message}
        </Banner>
      )}
      {data && (
        <>
          <SummaryCards summary={data} />
          <div className="flex flex-col items-stretch gap-3 md:flex-row md:flex-wrap md:items-stretch md:gap-4">
            <DaysChart summary={data} />
            <TopUsers users={data.topUsers} />
          </div>
        </>
      )}
      <Journal />
    </div>
  )
}
