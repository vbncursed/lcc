import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useEffect, useId, useRef, type ReactNode, type RefObject } from 'react'
import { createPortal } from 'react-dom'

import { cn, EASE_OUT } from '@/shared/lib'

type ModalProps = {
  open: boolean
  onClose: () => void
  title: string
  children: ReactNode
  footer?: ReactNode
  initialFocusRef?: RefObject<HTMLElement | null>
  size?: 'md' | 'lg'
}

const FOCUSABLE = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
].join(', ')

function lockPage() {
  const root = document.getElementById('root')
  // html is the scroller (index.css: overflow-y: scroll), so lock it too;
  // body alone no longer stops the page.
  const locked = [document.documentElement, document.body].map((el) => ({
    el,
    overflow: el.style.overflow,
  }))
  root?.setAttribute('inert', '')
  for (const { el } of locked) {
    el.style.overflow = 'hidden'
  }
  return () => {
    root?.removeAttribute('inert')
    for (const { el, overflow } of locked) {
      el.style.overflow = overflow
    }
  }
}

function useScrollLockAndFocus(
  open: boolean,
  initialFocusRef: RefObject<HTMLElement | null> | undefined,
) {
  const bodyRef = useRef<HTMLDivElement>(null)
  const closeRef = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (!open) {
      return undefined
    }
    const previous = document.activeElement
    const unlock = lockPage()
    const target =
      initialFocusRef?.current ??
      bodyRef.current?.querySelector<HTMLElement>(FOCUSABLE) ??
      closeRef.current
    target?.focus()
    return () => {
      unlock()
      if (previous instanceof HTMLElement && previous.isConnected) {
        previous.focus()
      }
    }
  }, [open, initialFocusRef])
  return { bodyRef, closeRef }
}

/** Keeps Tab and Shift+Tab cycling inside the dialog, pulling stray focus back in. */
function wrapTab(e: KeyboardEvent, dialog: HTMLElement) {
  const items = [...dialog.querySelectorAll<HTMLElement>(FOCUSABLE)]
  const [from, to] = e.shiftKey ? [items.at(0), items.at(-1)] : [items.at(-1), items.at(0)]
  const active = document.activeElement
  if (active === from || !dialog.contains(active)) {
    e.preventDefault()
    to?.focus()
  }
}

function useFocusTrap(open: boolean, onClose: () => void) {
  const dialogRef = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    if (!open) {
      return undefined
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose()
      } else if (e.key === 'Tab' && dialogRef.current) {
        wrapTab(e, dialogRef.current)
      }
    }
    document.addEventListener('keydown', onKeyDown)
    return () => document.removeEventListener('keydown', onKeyDown)
  }, [open, onClose])
  return dialogRef
}

type ModalHeaderProps = {
  titleId: string
  title: string
  closeRef: RefObject<HTMLButtonElement | null>
  onClose: () => void
}

function ModalHeader({ titleId, title, closeRef, onClose }: ModalHeaderProps) {
  return (
    <div
      className={[
        'flex flex-none items-center rounded-t-[calc(var(--radius-lg)-1px)] bg-header-block py-3',
        'pr-3 pl-4 text-on-header',
      ].join(' ')}
    >
      <h2 id={titleId} className="flex-1 text-sm leading-5 font-semibold">
        {title}
      </h2>
      <button
        ref={closeRef}
        type="button"
        aria-label="Закрыть"
        onClick={onClose}
        className={[
          'inline-flex size-11 flex-none cursor-pointer items-center justify-center',
          'rounded-round transition-colors hover:bg-white/15 focus-visible:outline-2',
          'focus-visible:outline-offset-[-2px] focus-visible:outline-on-header',
          'active:bg-white/25',
        ].join(' ')}
      >
        <svg
          aria-hidden="true"
          viewBox="0 0 16 16"
          width="16"
          height="16"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
        >
          <path d="m3.5 3.5 9 9m0-9-9 9" />
        </svg>
      </button>
    </div>
  )
}

export function Modal({
  open,
  onClose,
  title,
  children,
  footer,
  initialFocusRef,
  size = 'md',
}: ModalProps) {
  const titleId = useId()
  const reduced = useReducedMotion()
  const duration = reduced ? 0 : 0.15
  const { bodyRef, closeRef } = useScrollLockAndFocus(open, initialFocusRef)
  const dialogRef = useFocusTrap(open, onClose)

  return createPortal(
    <AnimatePresence>
      {open && (
        <motion.div
          data-testid="modal-backdrop"
          className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration, ease: EASE_OUT }}
          onPointerDown={(e) => {
            if (e.target === e.currentTarget) {
              onClose()
            }
          }}
        >
          <motion.dialog
            ref={dialogRef}
            open
            aria-modal="true"
            aria-labelledby={titleId}
            className={cn(
              'relative m-0 flex max-h-full w-full flex-col rounded-card border border-border',
              'bg-card p-0 text-text shadow-popover',
              size === 'md' ? 'max-w-[480px]' : 'max-w-[640px]',
            )}
            initial={{ opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 8 }}
            transition={{ duration, ease: EASE_OUT }}
          >
            <ModalHeader titleId={titleId} title={title} closeRef={closeRef} onClose={onClose} />
            <div
              ref={bodyRef}
              className="flex flex-col gap-4 overflow-y-auto overscroll-contain p-4"
            >
              {children}
            </div>
            {footer && (
              <div
                className={[
                  'flex flex-none justify-end gap-2 border-t border-border px-4 pt-3 pb-4',
                  'max-[480px]:flex-col max-[480px]:*:w-full',
                ].join(' ')}
              >
                {footer}
              </div>
            )}
          </motion.dialog>
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  )
}
