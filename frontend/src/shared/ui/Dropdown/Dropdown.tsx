import { useId, type KeyboardEvent } from 'react'

import { cn } from '@/shared/lib'

import type { Option } from './dropdown-types'

import { FieldNotes } from '../FieldNotes'
import { handleListKey, text } from './dropdown-keys'
import { useDropdownState } from './dropdown-state'
import { DropdownList } from './DropdownList'
import { DropdownTrigger } from './DropdownTrigger'

type DropdownProps<T extends string> = {
  label: string
  /** Keeps the label for assistive technology only, like `TextField`. */
  hideLabel?: boolean
  value: T | null
  options: ReadonlyArray<Option<T>>
  onChange: (value: T) => void
  placeholder?: string
  disabled?: boolean
  hint?: string
  error?: string
  id?: string
}

const labelClass = (hidden?: boolean) => cn('text-xs leading-4 text-muted', hidden && 'sr-only')

const fieldIds = (base: string) => ({
  labelId: `${base}-label`,
  listId: `${base}-list`,
  errorId: `${base}-error`,
  hintId: `${base}-hint`,
})

const describedBy = (...ids: Array<string | false | undefined>) =>
  ids.filter(Boolean).join(' ') || undefined

const firstValue = <T extends string>(
  selected: Option<T> | undefined,
  options: ReadonlyArray<Option<T>>,
) => selected?.value ?? options[0]?.value ?? null

export function Dropdown<T extends string>({
  label,
  hideLabel,
  value,
  options,
  onChange,
  placeholder = 'Выберите',
  disabled,
  hint,
  error,
  id,
}: DropdownProps<T>) {
  const autoId = useId()
  const baseId = id ?? autoId
  const { labelId, listId, errorId, hintId } = fieldIds(baseId)
  const selected = options.find((o) => o.value === value)
  const { rootRef, triggerRef, listRef, ...d } = useDropdownState(firstValue(selected, options))
  const shown = selected ? text(selected) : placeholder
  const activeIndex = options.findIndex((o) => o.value === d.activeValue)
  if (d.activeValue !== null && activeIndex < 0) {
    d.setActiveValue(null)
  }

  const choose = (v: T) => {
    onChange(v)
    d.closeToTrigger()
  }

  const moveTo = (i: number) => d.setActiveValue(options[i]?.value ?? null)

  const onListKeyDown = (e: KeyboardEvent) =>
    handleListKey(e, {
      options,
      activeIndex,
      moveTo,
      choose,
      closeToTrigger: d.closeToTrigger,
      close: d.closeList,
      setActive: d.setActiveValue,
    })

  return (
    <div ref={rootRef} className="flex flex-col gap-1">
      <label id={labelId} htmlFor={`${baseId}-trigger`} className={labelClass(hideLabel)}>
        {label}
      </label>
      <div className="relative">
        <DropdownTrigger
          triggerRef={triggerRef}
          id={`${baseId}-trigger`}
          labelledBy={`${labelId} ${baseId}-trigger`}
          listId={listId}
          shown={shown}
          placeholderShown={!selected}
          open={d.open}
          disabled={disabled}
          error={error}
          describedBy={describedBy(hint && hintId, error && errorId)}
          onToggle={d.toggle}
          onArrow={d.arrow}
        />
        <DropdownList
          open={d.open}
          listRef={listRef}
          listId={listId}
          labelId={labelId}
          baseId={baseId}
          options={options}
          value={value}
          activeValue={d.activeValue}
          activeIndex={activeIndex}
          onKeyDown={onListKeyDown}
          onChoose={choose}
          onHover={d.hover}
        />
      </div>
      <FieldNotes hintId={hintId} hint={hint} errorId={errorId} error={error} />
    </div>
  )
}
