import type { KeyboardEvent, RefObject } from 'react'

import { AnimatePresence, motion, useReducedMotion } from 'motion/react'

import { cn, EASE_OUT } from '@/shared/lib'

import type { Option } from './dropdown-types'

import { text } from './dropdown-keys'

export function Chevron({ open }: { open: boolean }) {
  return (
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
      className={cn('shrink-0 text-field-border-active transition-transform', open && 'rotate-180')}
    >
      <path d="M2 4.5 6 8.5 10 4.5" />
    </svg>
  )
}

function Check() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 14 14"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className="shrink-0 text-link"
    >
      <path d="M2.5 7.5 5.5 10.5 11.5 3.5" />
    </svg>
  )
}

type DropdownListProps<T extends string> = {
  open: boolean
  listRef: RefObject<HTMLUListElement | null>
  listId: string
  labelId: string
  baseId: string
  options: ReadonlyArray<Option<T>>
  value: T | null
  activeValue: T | null
  activeIndex: number
  onKeyDown: (e: KeyboardEvent) => void
  onChoose: (v: T) => void
  onHover: (v: T) => void
}

export function DropdownList<T extends string>({
  open,
  listRef,
  listId,
  labelId,
  baseId,
  options,
  value,
  activeValue,
  activeIndex,
  onKeyDown,
  onChoose,
  onHover,
}: DropdownListProps<T>) {
  const duration = useReducedMotion() ? 0 : 0.15
  const optionId = (i: number) => `${baseId}-opt-${i}`
  return (
    <AnimatePresence>
      {open && (
        <motion.ul
          ref={listRef}
          id={listId}
          role="listbox"
          tabIndex={-1}
          aria-labelledby={labelId}
          aria-activedescendant={activeIndex >= 0 ? optionId(activeIndex) : undefined}
          onKeyDown={onKeyDown}
          initial={{ opacity: 0, y: -4 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4 }}
          transition={{ duration, ease: EASE_OUT }}
          className={cn(
            'rounded-control border border-border bg-card shadow-popover',
            'absolute top-[calc(100%+4px)] right-0 left-0 z-20 max-h-60 overflow-x-hidden',
            'overflow-y-auto',
            'focus:outline-none',
          )}
        >
          {options.length === 0 && (
            <li
              role="option"
              aria-disabled="true"
              aria-selected="false"
              className="flex min-h-11 items-center px-4 py-2 text-sm leading-5 text-muted"
            >
              Нет вариантов
            </li>
          )}
          {options.map((o, i) => {
            const isSelected = o.value === value
            return (
              <li
                key={o.value}
                id={optionId(i)}
                role="option"
                aria-selected={isSelected}
                onClick={() => onChoose(o.value)}
                onPointerMove={() => {
                  if (o.value !== activeValue) {
                    onHover(o.value)
                  }
                }}
                className={cn(
                  'flex min-h-11 cursor-pointer items-center justify-between gap-2 border-border',
                  'text-text',
                  'border-t px-4 py-2 text-sm leading-5 first:border-t-0',
                  isSelected ? 'bg-selected font-semibold' : i === activeIndex && 'bg-zebra',
                )}
              >
                <span className="min-w-0 break-words">{text(o)}</span>
                {isSelected && <Check />}
              </li>
            )
          })}
        </motion.ul>
      )}
    </AnimatePresence>
  )
}
