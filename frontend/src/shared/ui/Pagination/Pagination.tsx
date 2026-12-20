import type { ComponentProps } from 'react'

import { GAP, cn, formatInteger, pageWindow, useIsPhone } from '@/shared/lib'

import { PageJump } from './PageJump'

type Props = {
  page: number
  pageSize: number
  /** Undefined while the first page loads: the strip's place is held so the layout stays put. */
  total: number | undefined
  onChange: (page: number) => void
}

// The jump field only helps once the number strip cannot show every page.
const JUMP_FROM_PAGES = 6

const BUTTON = [
  'inline-flex h-11 min-w-11 cursor-pointer items-center justify-center rounded-control border',
  'border-border bg-button-bg px-3 text-sm font-semibold text-button-text',
  'transition-[color,background-color,transform] duration-150 ease-out hover:bg-selected',
  'enabled:active:scale-[0.98] motion-reduce:active:scale-100',
  'disabled:cursor-default disabled:opacity-50',
  'disabled:hover:bg-button-bg aria-[current=page]:border-pill-selected',
  'aria-[current=page]:bg-pill-selected aria-[current=page]:text-on-pill-selected',
  'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-field-border-active',
].join(' ')

function PageButton({ className, ...props }: ComponentProps<'button'>) {
  return <button type="button" className={cn(BUTTON, className)} {...props} />
}

function Steps({
  page,
  count,
  onChange,
}: {
  page: number
  count: number
  onChange: Props['onChange']
}) {
  return (
    <>
      <PageButton disabled={page <= 1} onClick={() => onChange(page - 1)}>
        Назад
      </PageButton>
      {pageWindow(page, count).map((item, i, items) =>
        item === GAP ? (
          <span
            key={`gap-after-${items[i - 1]}`}
            aria-hidden="true"
            className="inline-flex h-11 min-w-7 items-center justify-center text-muted"
          >
            …
          </span>
        ) : (
          <PageButton
            key={item}
            aria-label={`Страница ${item}`}
            aria-current={item === page ? 'page' : undefined}
            onClick={() => onChange(item)}
          >
            {item}
          </PageButton>
        ),
      )}
      <PageButton disabled={page >= count} onClick={() => onChange(page + 1)}>
        Вперёд
      </PageButton>
    </>
  )
}

function PhonePager({
  page,
  count,
  onChange,
}: {
  page: number
  count: number
  onChange: Props['onChange']
}) {
  return (
    <nav aria-label="Страницы" className="flex flex-col gap-2 border-t border-border bg-card p-4">
      <div className="grid grid-cols-[1fr_auto_1fr] items-center gap-2">
        <PageButton disabled={page <= 1} onClick={() => onChange(page - 1)}>
          Назад
        </PageButton>
        <output className="px-1 text-center text-xs leading-4 text-muted">
          Страница {page} из {count}
        </output>
        <PageButton disabled={page >= count} onClick={() => onChange(page + 1)}>
          Вперёд
        </PageButton>
      </div>
      {count >= JUMP_FROM_PAGES && <PageJump page={page} count={count} phone onChange={onChange} />}
    </nav>
  )
}

export function Pagination({ page, pageSize, total, onChange }: Props) {
  const phone = useIsPhone()
  if (total === undefined) {
    return <div aria-hidden="true" className="h-17.25 border-t border-border max-md:h-19.25" />
  }
  const count = Math.ceil(total / pageSize)
  if (count <= 1) {
    return null
  }
  if (phone) {
    return <PhonePager page={page} count={count} onChange={onChange} />
  }
  const from = (page - 1) * pageSize + 1
  const to = Math.min(page * pageSize, total)
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border bg-card px-4 py-3">
      <output className="text-xs leading-4 text-muted">
        {formatInteger(from)}–{formatInteger(to)} из {formatInteger(total)}
      </output>
      <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
        <nav aria-label="Страницы" className="flex flex-wrap gap-2">
          <Steps page={page} count={count} onChange={onChange} />
        </nav>
        {count >= JUMP_FROM_PAGES && (
          <PageJump page={page} count={count} phone={false} onChange={onChange} />
        )}
      </div>
    </div>
  )
}
