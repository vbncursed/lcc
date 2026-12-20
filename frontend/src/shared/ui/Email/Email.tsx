import { Fragment } from 'react'

import { cn } from '@/shared/lib'

/** An address that may break after «@» and «.» instead of anywhere in the middle of a word. */
export function Email({ value, className }: { value: string; className?: string }) {
  const parts = [...value.matchAll(/[^@.]*[@.]?/g)].filter((m) => m[0] !== '')
  return (
    <span className={cn('wrap-break-word', className)}>
      {parts.map((m) => (
        <Fragment key={m.index}>
          {m.index > 0 && <wbr />}
          {m[0]}
        </Fragment>
      ))}
    </span>
  )
}
