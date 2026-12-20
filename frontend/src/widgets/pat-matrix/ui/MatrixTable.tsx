/* oxlint-disable react/no-array-index-key -- server data has no ids and is never reordered */
/* oxlint-disable jsx-a11y/no-noninteractive-tabindex -- a scrollable region must be keyboard-reachable */
import type { BlockDto, CellDto } from '@/shared/api'

import { cn } from '@/shared/lib'

import { TONE_BG } from '../lib/tone'
import { ToneIcon } from './ToneIcon'

type TableBlock = Extract<BlockDto, { kind: 'table' }>

// A first line is the label, the rest is a smaller clarification.
function CellText({ text, plain }: { text: string; plain?: boolean }) {
  const [label, ...rest] = text.split('\n')
  return (
    <span className="min-w-0">
      <span className={cn('block', !plain && 'font-semibold')}>{label}</span>
      {rest.length > 0 && (
        <span className="block text-xs leading-4 whitespace-pre-line">{rest.join('\n')}</span>
      )}
    </span>
  )
}

const span = (n: number | null | undefined) => (n && n > 1 ? n : undefined)

// Leading cells before the first toned one name the row; a row without tones has one.
// Known limit: untoned data cells that directly follow the headers in a row with tones are
// taken for headers too. The API has no header flag; if such sheets appear, send it from the
// backend.
const headerCount = (row: CellDto[]) => {
  const firstTone = row.findIndex((c) => c.tone)
  return firstTone < 0 ? 1 : firstTone
}

// Column where each cell starts, counting cells that earlier rows cover with a rowspan.
function startColumns(rows: CellDto[][]): number[][] {
  const busyUntil: number[] = []
  return rows.map((row, r) => {
    let col = 0
    return row.map((cell) => {
      while ((busyUntil[col] ?? 0) > r) {
        col += 1
      }
      const start = col
      const width = span(cell.colspan) ?? 1
      for (let i = 0; i < width; i += 1) {
        busyUntil[start + i] = r + (span(cell.rowspan) ?? 1)
      }
      col += width
      return start
    })
  })
}

const BORDER = 'border-r border-b border-border last:border-r-0'

function HeaderCell({ cell, pinned }: { cell: CellDto; pinned: boolean }) {
  return (
    <th
      scope={span(cell.colspan) ? 'colgroup' : 'col'}
      colSpan={span(cell.colspan)}
      rowSpan={span(cell.rowspan)}
      className={cn(
        BORDER,
        pinned && 'sticky left-0 z-1',
        'bg-header-columns p-3 text-left align-middle text-[11px] leading-4 font-semibold',
        'text-on-columns md:text-xs',
      )}
    >
      {cell.text}
    </th>
  )
}

type BodyCellProps = { cell: CellDto; header: boolean; pinned: boolean; textOnly: boolean }

function RowHeaderCell({ cell, pinned, textOnly }: Omit<BodyCellProps, 'header'>) {
  const rowSpan = span(cell.rowspan)
  return (
    <th
      scope={rowSpan ? 'rowgroup' : 'row'}
      rowSpan={rowSpan}
      colSpan={span(cell.colspan)}
      className={cn(
        BORDER,
        'p-3 text-left align-top',
        pinned && 'sticky left-0 z-1',
        rowSpan || textOnly ? 'font-semibold' : 'font-normal',
        rowSpan ? 'bg-zebra' : 'bg-card',
        textOnly && 'whitespace-pre-line',
      )}
    >
      {textOnly ? cell.text : <CellText text={cell.text} plain />}
    </th>
  )
}

function DataCell({ cell }: { cell: CellDto }) {
  const tone = cell.tone && Object.hasOwn(TONE_BG, cell.tone) ? cell.tone : undefined
  return (
    <td
      colSpan={span(cell.colspan)}
      rowSpan={span(cell.rowspan)}
      data-tone={tone}
      className={cn(BORDER, 'p-3 align-top text-text', tone ? TONE_BG[tone] : 'bg-card')}
    >
      <div className="flex items-start gap-2">
        {tone && <ToneIcon tone={tone} />}
        <CellText text={cell.text} plain={!tone} />
      </div>
    </td>
  )
}

function BodyCell({ header, ...rest }: BodyCellProps) {
  return header ? <RowHeaderCell {...rest} /> : <DataCell cell={rest.cell} />
}

function Table({ block }: { block: TableBlock }) {
  const head = block.rows.slice(0, block.header_rows)
  const body = block.rows.slice(block.header_rows)
  const headStarts = startColumns(head)
  const starts = startColumns(body)
  const textOnly = !block.rows.some((r) => r.some((c) => c.tone))
  return (
    <section
      tabIndex={0}
      aria-label={block.caption ?? 'Таблица матрицы'}
      className={[
        'overflow-x-auto overscroll-x-contain focus-visible:outline-2',
        'focus-visible:-outline-offset-2 focus-visible:outline-field-border-active',
      ].join(' ')}
    >
      <table
        className={cn(
          'w-full border-separate border-spacing-0 text-sm leading-5',
          textOnly ? 'min-w-[720px]' : 'min-w-[960px]',
        )}
      >
        {block.caption && (
          <caption className="p-3 text-left font-semibold">{block.caption}</caption>
        )}
        <thead>
          {head.map((row, r) => (
            <tr key={r}>
              {row.map((cell, c) => (
                <HeaderCell key={c} cell={cell} pinned={headStarts[r]?.[c] === 0} />
              ))}
            </tr>
          ))}
        </thead>
        <tbody className="[&>tr:last-child>*]:border-b-0">
          {body.map((row, r) => {
            const headers = headerCount(row)
            return (
              <tr key={r}>
                {row.map((cell, c) => (
                  <BodyCell
                    key={c}
                    cell={cell}
                    header={c < headers}
                    pinned={starts[r]?.[c] === 0}
                    textOnly={textOnly}
                  />
                ))}
              </tr>
            )
          })}
        </tbody>
      </table>
    </section>
  )
}

function Block({ block }: { block: BlockDto }) {
  if (block.kind === 'table') {
    return <Table block={block} />
  }
  if (block.kind === 'heading') {
    return <h3 className="px-4 pt-4 text-base font-semibold">{block.text}</h3>
  }
  return <p className="px-4 py-2 text-xs leading-4 text-muted">{block.text}</p>
}

export function MatrixTable({ blocks }: { blocks: BlockDto[] }) {
  return blocks.map((block, i) => <Block key={i} block={block} />)
}
