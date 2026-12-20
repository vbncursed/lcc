import { useId, type KeyboardEvent } from 'react'

import { cn, nextIndex } from '@/shared/lib'

import { panelId, tabId } from './ids'

type TabsProps = {
  items: ReadonlyArray<{ id: string; label: string }>
  value: string
  onChange: (id: string) => void
  idPrefix?: string
  // pills: scrollable row of separate buttons, for many or long labels
  variant?: 'bar' | 'pills'
  label?: string
}

const BASE =
  'h-11 cursor-pointer px-4 text-sm leading-5 font-semibold ' +
  'focus-visible:outline-2 focus-visible:outline-field-border-active'
const BAR = 'flex-1 border-t-[3px] focus-visible:-outline-offset-2 active:bg-zebra'
const BAR_STATE = { true: 'border-accent text-link', false: 'border-transparent text-muted' }
const PILL =
  'flex-none rounded-control border whitespace-nowrap ' +
  'transition-[background-color,transform] duration-150 ease-out focus-visible:outline-offset-2'
const PILL_STATE = {
  true: 'border-pill-selected bg-pill-selected text-on-pill-selected',
  false:
    'border-border bg-button-bg text-button-text hover:bg-selected ' +
    'active:scale-[0.98] active:bg-selected motion-reduce:active:scale-100',
}

const tabClass = (pills: boolean, selected: boolean) =>
  cn(BASE, pills ? PILL : BAR, (pills ? PILL_STATE : BAR_STATE)[`${selected}`])

type TabButtonProps = {
  id: string
  controls: string | undefined
  label: string
  selected: boolean
  pills: boolean
  onSelect: () => void
  onKeyDown: (e: KeyboardEvent) => void
}

function TabButton(p: TabButtonProps) {
  return (
    <button
      id={p.id}
      aria-controls={p.controls}
      type="button"
      role="tab"
      aria-selected={p.selected}
      tabIndex={p.selected ? 0 : -1}
      onClick={p.onSelect}
      onKeyDown={p.onKeyDown}
      className={tabClass(p.pills, p.selected)}
    >
      {p.label}
    </button>
  )
}

export function Tabs({ items, value, onChange, idPrefix, variant = 'bar', label }: TabsProps) {
  const uid = useId()
  const prefix = idPrefix ?? uid

  const onKeyDown = (e: KeyboardEvent, index: number) => {
    const target = nextIndex(e.key, index, items.length - 1, 'horizontal')
    const item = target === undefined ? undefined : items[target]
    if (target === undefined || !item) {
      return
    }
    e.preventDefault()
    onChange(item.id)
    document.getElementById(tabId(prefix, item.id))?.focus()
  }

  const pills = variant === 'pills'
  return (
    <div
      role="tablist"
      aria-label={label}
      className={cn(
        'flex border-b border-border bg-card',
        pills && 'gap-2 overflow-x-auto px-4 py-3',
      )}
    >
      {items.map((item, i) => (
        <TabButton
          key={item.id}
          id={tabId(prefix, item.id)}
          controls={idPrefix ? panelId(idPrefix, item.id) : undefined}
          label={item.label}
          selected={item.id === value}
          pills={pills}
          onSelect={() => onChange(item.id)}
          onKeyDown={(e) => onKeyDown(e, i)}
        />
      ))}
    </div>
  )
}
