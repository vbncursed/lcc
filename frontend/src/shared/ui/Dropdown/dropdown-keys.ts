import type { KeyboardEvent } from 'react'

import type { Option } from './dropdown-types'

export const text = <T extends string>(o: Option<T>) => o.label ?? o.value

type KeyCtx<T extends string> = {
  options: ReadonlyArray<Option<T>>
  activeIndex: number
  moveTo: (i: number) => void
  choose: (v: T) => void
  closeToTrigger: () => void
  close: () => void
  setActive: (v: T) => void
}

const isPlainChar = (e: KeyboardEvent) =>
  e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey

function typeAhead<T extends string>(e: KeyboardEvent, c: KeyCtx<T>) {
  if (!isPlainChar(e)) {
    return false
  }
  const ch = e.key.toLocaleLowerCase()
  const { options, activeIndex } = c
  const rotated = [...options.slice(activeIndex + 1), ...options.slice(0, activeIndex + 1)]
  const hit = rotated.find((o) => text(o).toLocaleLowerCase().startsWith(ch))
  if (hit) {
    c.setActive(hit.value)
  }
  return true
}

function pickActive<T extends string>(c: KeyCtx<T>) {
  const picked = c.options[c.activeIndex]
  if (picked) {
    c.choose(picked.value)
  }
}

const KEY_HANDLERS = new Map<string, <T extends string>(c: KeyCtx<T>) => void>([
  ['ArrowDown', (c) => c.moveTo(Math.min(c.activeIndex + 1, c.options.length - 1))],
  ['ArrowUp', (c) => c.moveTo(Math.max(c.activeIndex - 1, 0))],
  ['Home', (c) => c.moveTo(0)],
  ['End', (c) => c.moveTo(c.options.length - 1)],
  ['Enter', pickActive],
  [' ', pickActive],
  ['Escape', (c) => c.closeToTrigger()],
])

export function handleListKey<T extends string>(e: KeyboardEvent, c: KeyCtx<T>) {
  if (e.key === 'Tab') {
    c.close()
    return
  }
  const handler = KEY_HANDLERS.get(e.key)
  if (handler) {
    handler(c)
  } else if (!typeAhead(e, c)) {
    return
  }
  e.preventDefault()
}
