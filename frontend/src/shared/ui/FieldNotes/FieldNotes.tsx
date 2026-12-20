type FieldNotesProps = {
  hintId: string
  hint?: string
  /** «status» for a hint that changes while the person types, so it is announced. */
  hintRole?: 'status'
  errorId: string
  error?: string
}

// One wrapper (one grid row in CalcForm's subgrid) holding the hint, then the error.
export function FieldNotes({ hintId, hint, hintRole, errorId, error }: FieldNotesProps) {
  if (!hint && !error) {
    return null
  }
  return (
    <div className="flex flex-col gap-1">
      {hint && (
        <p id={hintId} role={hintRole} className="text-xs leading-4 text-muted">
          {hint}
        </p>
      )}
      {error && (
        <p id={errorId} tabIndex={-1} className="text-xs leading-4 text-error">
          {error}
        </p>
      )}
    </div>
  )
}
