import type { SheetDto, ToneDto } from '@/shared/api'

import { cn } from '@/shared/lib'

import { TONE_BG } from '../lib/tone'
import { MatrixTable } from './MatrixTable'
import { ToneIcon } from './ToneIcon'

const LEGEND: ReadonlyArray<{ tone: ToneDto; label: string }> = [
  { tone: 'good', label: 'Рекомендуется' },
  { tone: 'conditional', label: 'Возможен' },
  { tone: 'bad', label: 'Не рекомендуется / не применимо' },
]

function Legend() {
  return (
    <ul
      aria-label="Обозначения"
      className="flex flex-wrap items-center gap-3 border-b border-border px-4 py-3"
    >
      {LEGEND.map(({ tone, label }) => (
        <li
          key={tone}
          className={cn(
            'inline-flex items-center gap-2 rounded-round py-1 pr-3 pl-2 text-sm font-semibold',
            'text-text',
            TONE_BG[tone],
          )}
        >
          <ToneIcon tone={tone} />
          {label}
        </li>
      ))}
    </ul>
  )
}

export function MatrixSheetView({ sheet }: { sheet: SheetDto }) {
  const hasTones = sheet.blocks.some(
    (b) => b.kind === 'table' && b.rows.some((r) => r.some((c) => c.tone)),
  )
  return (
    <>
      {hasTones && <Legend />}
      <MatrixTable blocks={sheet.blocks} />
    </>
  )
}
