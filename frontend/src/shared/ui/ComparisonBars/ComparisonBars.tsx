import { cn, formatInteger } from '@/shared/lib'

type Item = { label: string; value: number; tone: 'accent' | 'muted' }

const safe = (v: number) => (Number.isFinite(v) ? Math.max(0, v) : 0)

export function ComparisonBars({ items }: { items: readonly Item[] }) {
  const max = Math.max(0, ...items.map((i) => safe(i.value)))

  return (
    <ul className="flex flex-col gap-3">
      {items.map((item) => (
        <li key={item.label} className="flex items-center gap-3 text-sm leading-5">
          <span className="w-16 shrink-0 text-muted">{item.label}</span>
          <div className="min-w-0 flex-1">
            <div
              data-bar
              style={{ width: `${max > 0 ? (safe(item.value) / max) * 100 : 0}%` }}
              className={cn(
                'h-4 rounded-round',
                item.tone === 'accent' ? 'bg-series-objects' : 'bg-muted',
              )}
            />
          </div>
          <span className="font-semibold text-text tabular-nums">{formatInteger(item.value)}</span>
        </li>
      ))}
    </ul>
  )
}
