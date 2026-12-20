import type { RefObject } from 'react'

import { cn } from '@/shared/lib'

import { Chevron } from './DropdownList'

type DropdownTriggerProps = {
  triggerRef: RefObject<HTMLButtonElement | null>
  id: string
  labelledBy: string
  listId: string
  shown: string
  placeholderShown: boolean
  open: boolean
  disabled?: boolean
  error?: string
  describedBy?: string
  onToggle: () => void
  onArrow: () => void
}

export function DropdownTrigger({
  triggerRef,
  id,
  labelledBy,
  listId,
  shown,
  placeholderShown,
  open,
  disabled,
  error,
  describedBy,
  onToggle,
  onArrow,
}: DropdownTriggerProps) {
  return (
    <button
      ref={triggerRef}
      id={id}
      type="button"
      title={shown}
      disabled={disabled}
      aria-haspopup="listbox"
      aria-expanded={open}
      aria-controls={listId}
      aria-labelledby={labelledBy}
      // A button trigger carries the state of the value it edits;
      // aria-invalid is the field-error signal.
      // oxlint-disable-next-line jsx-a11y/role-supports-aria-props
      aria-invalid={error ? true : undefined}
      aria-describedby={describedBy}
      onClick={onToggle}
      onKeyDown={(e) => {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault()
          onArrow()
        }
      }}
      className={cn(
        'rounded-control border border-field-border-active bg-card px-4 text-text',
        'flex h-11 w-full cursor-pointer items-center justify-between gap-2 text-left text-sm',
        'leading-5',
        'focus-visible:outline-2 focus-visible:outline-offset-2',
        'focus-visible:outline-field-border-active active:bg-zebra',
        'disabled:cursor-not-allowed disabled:opacity-50',
        error && 'border-error',
      )}
    >
      <span className={cn('truncate', placeholderShown && 'text-muted')}>{shown}</span>
      <Chevron open={open} />
    </button>
  )
}
