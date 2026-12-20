/* oxlint-disable jsx-a11y/no-noninteractive-tabindex -- a scrollable list must be keyboard-reachable */
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useId, useState } from 'react'

import type { Download } from '@/entities/download'

import { EASE_OUT, SECTION_DURATION_S } from '@/shared/lib'
import { Button } from '@/shared/ui'

import { paramEntries, paramsSummary, type FieldLabel } from '../model/params'

type Props = { params: Download['params']; email: string; fields?: readonly FieldLabel[] }

/** A short line (region, terrain, price level) and a toggle for the full list of form values. */
export function ParamsCell({ params, email, fields }: Props) {
  const [open, setOpen] = useState(false)
  const reduced = useReducedMotion()
  const listId = useId()
  const entries = paramEntries(params, fields)
  return (
    <div className="flex flex-col items-start gap-1">
      <span className="wrap-anywhere">{paramsSummary(params, fields) || '—'}</span>
      {entries.length > 0 && (
        <Button
          variant="link"
          className="md:min-h-0"
          aria-expanded={open}
          aria-controls={open ? listId : undefined}
          aria-label={`${open ? 'Свернуть' : `Все ${entries.length} полей`}: ${email}`}
          onClick={() => setOpen((v) => !v)}
        >
          {open ? 'Свернуть' : `Все ${entries.length} полей`}
        </Button>
      )}
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            id={listId}
            className="w-full overflow-hidden"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: reduced ? 0 : SECTION_DURATION_S, ease: EASE_OUT }}
          >
            <section
              aria-label="Параметры расчёта"
              tabIndex={0}
              className={[
                'max-h-72 overflow-y-auto focus-visible:outline-2 focus-visible:-outline-offset-2',
                'focus-visible:outline-field-border-active',
              ].join(' ')}
            >
              <dl
                className={[
                  'grid grid-cols-1 gap-x-3 gap-y-1',
                  'md:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]',
                ].join(' ')}
              >
                {entries.map((e) => (
                  <div key={e.id} className="contents">
                    <dt className="text-xs leading-4 wrap-anywhere text-muted">{e.label}</dt>
                    <dd className="m-0 text-xs leading-4 wrap-anywhere">{e.value}</dd>
                  </div>
                ))}
              </dl>
            </section>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}
