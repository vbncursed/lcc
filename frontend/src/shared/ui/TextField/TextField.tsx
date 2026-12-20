import { useId, type InputHTMLAttributes, type ReactNode } from 'react'

import { cn } from '@/shared/lib'

import { FieldNotes } from '../FieldNotes'

type TextFieldProps = InputHTMLAttributes<HTMLInputElement> & {
  label: string
  hideLabel?: boolean
  hint?: string
  hintRole?: 'status'
  error?: string
  describedBy?: string
  overlay?: ReactNode
  trailing?: ReactNode
}

export function TextField({
  label,
  hideLabel,
  hint,
  hintRole,
  error,
  describedBy: extraDescribedBy,
  overlay,
  trailing,
  id,
  className,
  ...props
}: TextFieldProps) {
  const autoId = useId()
  const inputId = id ?? autoId
  const hintId = `${inputId}-hint`
  const errorId = `${inputId}-error`
  const describedBy =
    [hint && hintId, error && errorId, extraDescribedBy].filter(Boolean).join(' ') || undefined

  return (
    <div className="flex flex-col gap-1">
      <label
        htmlFor={inputId}
        className={cn('text-xs leading-4 text-muted', hideLabel && 'sr-only')}
      >
        {label}
      </label>
      <div className="relative">
        <input
          {...props}
          id={inputId}
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy}
          className={cn(
            'h-11 w-full rounded-control border border-field-border bg-card px-3 text-base',
            'text-text placeholder:text-muted',
            'focus:border-field-border-active focus:ring-1 focus:ring-field-border-active',
            'focus:outline-none',
            error && 'border-error ring-1 ring-error focus:border-error focus:ring-error',
            trailing && 'pr-13',
            className,
          )}
        />
        {overlay}
        {trailing && <div className="absolute top-1 right-1">{trailing}</div>}
      </div>
      <FieldNotes hintId={hintId} hint={hint} hintRole={hintRole} errorId={errorId} error={error} />
    </div>
  )
}
