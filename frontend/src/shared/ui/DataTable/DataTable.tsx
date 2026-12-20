/* oxlint-disable jsx-a11y/no-noninteractive-tabindex -- a scrollable region must be keyboard-reachable */
import type { ReactNode } from 'react'

import { cn } from '@/shared/lib'

type Column<Row> = {
  key: keyof Row & string
  header: ReactNode
  align?: 'start' | 'end'
  render?: (row: Row) => ReactNode
}

type DataTableProps<Row> = {
  columns: ReadonlyArray<Column<Row>>
  rows: readonly Row[]
  rowKey: (row: Row) => string
  selectedKey?: string
  selectedLabel?: string
  caption: string
  emptyText?: string
}

const alignClass = (c: { align?: 'start' | 'end' }) =>
  c.align === 'end' ? 'text-right' : 'text-left'

const cell = 'border-border px-2 py-3 align-top tabular-nums not-first:border-l md:px-4'

export function DataTable<Row>({
  columns,
  rows,
  rowKey,
  selectedKey,
  selectedLabel = 'Выделенная строка:',
  caption,
  emptyText = 'Нет данных',
}: DataTableProps<Row>) {
  return (
    <section
      tabIndex={0}
      aria-label={caption}
      className={[
        'overflow-x-auto focus-visible:outline-2 focus-visible:-outline-offset-2',
        'focus-visible:outline-field-border-active',
      ].join(' ')}
    >
      <table className="w-full border-separate border-spacing-0 text-[13px] leading-5 md:text-sm">
        <caption className="sr-only">{caption}</caption>
        <thead>
          <tr>
            {columns.map((c) => (
              <th
                key={c.key}
                scope="col"
                className={cn(
                  cell,
                  'border-b bg-header-columns text-[11px] leading-4 font-semibold text-on-columns',
                  'md:text-xs',
                  alignClass(c),
                )}
              >
                {c.header}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.length === 0 && (
            <tr>
              <td colSpan={columns.length} className={cn(cell, 'bg-card text-center text-muted')}>
                {emptyText}
              </td>
            </tr>
          )}
          {rows.map((row, i) => {
            const key = rowKey(row)
            const selected = key === selectedKey
            const last = i === rows.length - 1
            const zebra = i % 2 === 1 ? 'bg-zebra' : 'bg-card'
            return (
              <tr
                key={key}
                data-selected={selected || undefined}
                className={cn('group', selected ? 'bg-selected' : zebra)}
              >
                {columns.map((c, col) => (
                  <td
                    key={c.key}
                    className={cn(
                      cell,
                      'bg-inherit text-text [&_a]:text-link [&_a]:underline',
                      'group-data-selected:first:shadow-[inset_4px_0_0_var(--accent)]',
                      !last && 'border-b',
                      alignClass(c),
                    )}
                  >
                    {selected && col === 0 && <span className="sr-only">{selectedLabel} </span>}
                    {c.render ? c.render(row) : String(row[c.key])}
                  </td>
                ))}
              </tr>
            )
          })}
        </tbody>
      </table>
    </section>
  )
}
