import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useId, useRef, useState, type ReactNode, type RefObject } from 'react'

import { cn, EASE_OUT, SECTION_DURATION_S } from '@/shared/lib'

import { Card } from '../Card'

type SectionAccordionProps = {
  title: string
  count?: number | string
  defaultOpen?: boolean
  open?: boolean
  onOpenChange?: (open: boolean) => void
  children: ReactNode
}

type AccordionHeadProps = Pick<SectionAccordionProps, 'title' | 'count'> & {
  id: string
  headRef: RefObject<HTMLButtonElement | null>
  open: boolean
  bodyId: string
  onToggle: () => void
}

function AccordionHead({
  id: headId,
  headRef,
  open,
  bodyId,
  title,
  count,
  onToggle,
}: AccordionHeadProps) {
  return (
    <button
      id={headId}
      ref={headRef}
      type="button"
      aria-expanded={open}
      aria-controls={bodyId}
      onClick={onToggle}
      className={cn(
        'flex min-h-11 w-full cursor-pointer items-center justify-between gap-4 bg-header-block',
        'px-4 py-3 text-left text-on-header active:brightness-95',
        'rounded-t-[calc(var(--radius-lg)-1px)]',
        'aria-[expanded=false]:rounded-b-[calc(var(--radius-lg)-1px)]',
        'text-sm leading-5 font-semibold',
        'focus-visible:outline-2 focus-visible:-outline-offset-4 focus-visible:outline-on-header',
      )}
    >
      <span className="min-w-0">{title}</span>
      <span className="flex shrink-0 items-center gap-2 text-xs leading-4">
        {count !== undefined && <span className="whitespace-nowrap">{count}</span>}
        <svg
          width="12"
          height="12"
          viewBox="0 0 12 12"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
          aria-hidden="true"
          className={cn('transition-transform', open && 'rotate-180')}
        >
          <path d="M2 4.5 6 8.5 10 4.5" />
        </svg>
      </span>
    </button>
  )
}

export function SectionAccordion({
  title,
  count,
  defaultOpen = false,
  open: controlledOpen,
  onOpenChange,
  children,
}: SectionAccordionProps) {
  const [innerOpen, setInnerOpen] = useState(defaultOpen)
  const open = controlledOpen ?? innerOpen
  const reduced = useReducedMotion()
  const [clipping, setClipping] = useState(false)
  const id = useId()
  const headId = `${id}-head`
  const headRef = useRef<HTMLButtonElement>(null)
  const clicked = useRef(false)
  const bodyId = `${id}-body`

  return (
    <Card>
      <h3>
        <AccordionHead
          id={headId}
          headRef={headRef}
          open={open}
          bodyId={bodyId}
          title={title}
          count={count}
          onToggle={() => {
            clicked.current = !open
            setInnerOpen(!open)
            onOpenChange?.(!open)
          }}
        />
      </h3>
      <AnimatePresence initial={false}>
        {open && (
          <motion.section
            id={bodyId}
            aria-labelledby={headId}
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            // Exit frames are frozen props, so the exit clips itself; growth clips via state.
            exit={{ height: 0, opacity: 0, overflow: 'hidden' }}
            style={{ overflow: clipping ? 'hidden' : 'visible' }}
            transition={{ duration: reduced ? 0 : SECTION_DURATION_S, ease: EASE_OUT }}
            onAnimationStart={() => setClipping(true)}
            onAnimationComplete={() => {
              setClipping(false)
              // The section above has finished collapsing,
              // so the new header can be put back in view.
              if (clicked.current) {
                clicked.current = false
                headRef.current?.scrollIntoView({
                  block: 'nearest',
                  behavior: reduced ? 'auto' : 'smooth',
                })
              }
            }}
          >
            <Card.Body>{children}</Card.Body>
          </motion.section>
        )}
      </AnimatePresence>
    </Card>
  )
}
