import { useCallback, useEffect, useRef, useState, type RefObject } from 'react'

function useCloseOnOutsidePointer(
  open: boolean,
  rootRef: RefObject<HTMLDivElement | null>,
  listRef: RefObject<HTMLUListElement | null>,
  closeList: () => void,
) {
  useEffect(() => {
    if (!open) {
      return undefined
    }
    listRef.current?.focus()
    const onPointerDown = (e: PointerEvent) => {
      if (!(e.target instanceof Node) || !rootRef.current?.contains(e.target)) {
        closeList()
      }
    }
    document.addEventListener('pointerdown', onPointerDown)
    return () => document.removeEventListener('pointerdown', onPointerDown)
  }, [open, closeList, rootRef, listRef])
}

function useScrollActiveIntoView(
  open: boolean,
  activeValue: string | null,
  listRef: RefObject<HTMLUListElement | null>,
) {
  // Pointer-driven highlight must not scroll the list under the cursor.
  const hovered = useRef(false)
  useEffect(() => {
    if (hovered.current) {
      hovered.current = false
      return
    }
    const activeId = listRef.current?.getAttribute('aria-activedescendant')
    if (open && activeValue !== null && activeId) {
      document.getElementById(activeId)?.scrollIntoView({ block: 'nearest' })
    }
  }, [open, activeValue, listRef])
  return () => {
    hovered.current = true
  }
}

export function useDropdownState<T extends string>(initialActive: T | null) {
  const [open, setOpen] = useState(false)
  const [activeValue, setActiveValue] = useState<T | null>(null)
  const rootRef = useRef<HTMLDivElement>(null)
  const triggerRef = useRef<HTMLButtonElement>(null)
  const listRef = useRef<HTMLUListElement>(null)
  const closeList = useCallback(() => setOpen(false), [])

  useCloseOnOutsidePointer(open, rootRef, listRef, closeList)
  const markHovered = useScrollActiveIntoView(open, activeValue, listRef)

  const openList = () => {
    setActiveValue(initialActive)
    setOpen(true)
  }

  const closeToTrigger = () => {
    setOpen(false)
    triggerRef.current?.focus()
  }

  const hover = (v: T) => {
    markHovered()
    setActiveValue(v)
  }

  return {
    open,
    activeValue,
    setActiveValue,
    rootRef,
    triggerRef,
    listRef,
    openList,
    closeList,
    closeToTrigger,
    toggle: () => (open ? closeList() : openList()),
    arrow: () => {
      if (!open) {
        openList()
      }
    },
    hover,
  }
}
