import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useEffect, useId, useRef, useState, type KeyboardEvent, type RefObject } from 'react'

import { ROLE_LABEL } from '@/entities/user'
import { useLogout } from '@/features/auth-logout'
import { cn, EASE_OUT, nextIndex } from '@/shared/lib'

type UserMenuProps = { email: string; isAdmin: boolean; switchLabel: string; onSwitch: () => void }

const ITEM = [
  'flex min-h-11 w-full cursor-pointer items-center px-4 text-left text-sm leading-5',
  'text-text hover:bg-zebra focus-visible:bg-zebra active:bg-zebra focus-visible:outline-none',
  'not-first:border-t not-first:border-border',
].join(' ')

const TRIGGER = [
  'inline-flex size-11 cursor-pointer items-center justify-center rounded-control',
  'border border-field-border-active bg-button-bg text-button-text transition-colors',
  'hover:bg-selected focus-visible:outline-2 focus-visible:outline-offset-2',
  'focus-visible:outline-field-border-active active:bg-selected',
].join(' ')

const menuItems = (menu: HTMLElement | null) => [
  ...(menu?.querySelectorAll<HTMLElement>('[role=menuitem]') ?? []),
]

type PanelProps = Pick<UserMenuProps, 'email' | 'isAdmin' | 'switchLabel'> & {
  open: boolean
  menuId: string
  menuRef: RefObject<HTMLDivElement | null>
  onSwitch: () => void
  onLogout: () => void
}

function UserMenuPanel({
  open,
  menuId,
  menuRef,
  email,
  isAdmin,
  switchLabel,
  onSwitch,
  onLogout,
}: PanelProps) {
  const reduced = useReducedMotion()
  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0, y: -4 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4 }}
          transition={{ duration: reduced ? 0 : 0.15, ease: EASE_OUT }}
          className={cn(
            'absolute top-full right-4 z-20 mt-1 w-[min(300px,calc(100%-32px))]',
            'overflow-hidden rounded-card border border-border bg-card shadow-popover',
          )}
        >
          <div className="flex flex-col gap-1 border-b border-border p-4">
            <span className="text-xs leading-4 text-muted">Вы вошли как</span>
            <span className="text-sm leading-5 font-semibold break-all text-text">{email}</span>
            <span className="text-xs leading-4 text-muted">
              {ROLE_LABEL[isAdmin ? 'admin' : 'user']}
            </span>
          </div>
          <div ref={menuRef} id={menuId} role="menu" aria-label="Профиль">
            {isAdmin && (
              <button
                type="button"
                role="menuitem"
                tabIndex={-1}
                className={ITEM}
                onClick={onSwitch}
              >
                {switchLabel}
              </button>
            )}
            <button type="button" role="menuitem" tabIndex={-1} className={ITEM} onClick={onLogout}>
              Выйти
            </button>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  )
}

function ProfileIcon() {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      className="size-5"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <circle cx="12" cy="8" r="4" />
      <path d="M4 21a8 8 0 0 1 16 0" />
    </svg>
  )
}

type MenuKeys = {
  button: HTMLButtonElement | null
  menu: HTMLElement | null
  setOpen: (open: boolean) => void
}

function openOnArrowDown(e: KeyboardEvent, { button, setOpen }: MenuKeys) {
  if (e.key === 'ArrowDown' && e.target === button) {
    e.preventDefault()
    setOpen(true)
  }
}

function moveFocus(e: KeyboardEvent, menu: HTMLElement | null) {
  const list = menuItems(menu)
  const at = list.findIndex((el) => el === document.activeElement)
  const target = nextIndex(e.key, at, list.length - 1, 'vertical')
  if (target !== undefined) {
    e.preventDefault()
    list[target]?.focus()
  }
}

function handleOpenKey(e: KeyboardEvent, { button, menu, setOpen }: MenuKeys) {
  if (e.key === 'Tab') {
    setOpen(false)
    return
  }
  if (e.key === 'Escape') {
    e.preventDefault()
    setOpen(false)
    button?.focus()
    return
  }
  moveFocus(e, menu)
}

/** Closes the open menu on a pointer press outside `root`; focuses the first item on open. */
function useDismissOnOutside(
  open: boolean,
  root: RefObject<HTMLElement | null>,
  menu: RefObject<HTMLElement | null>,
  setOpen: (open: boolean) => void,
) {
  useEffect(() => {
    if (!open) {
      return undefined
    }
    menuItems(menu.current)[0]?.focus()
    const onPointerDown = (e: PointerEvent) => {
      if (!(e.target instanceof Node) || !root.current?.contains(e.target)) {
        setOpen(false)
      }
    }
    document.addEventListener('pointerdown', onPointerDown)
    return () => document.removeEventListener('pointerdown', onPointerDown)
  }, [open, root, menu, setOpen])
}

export function UserMenu({ email, isAdmin, switchLabel, onSwitch }: UserMenuProps) {
  const menuId = useId()
  const logout = useLogout()
  const [open, setOpen] = useState(false)
  const rootRef = useRef<HTMLDivElement>(null)
  const buttonRef = useRef<HTMLButtonElement>(null)
  const menuRef = useRef<HTMLDivElement>(null)

  useDismissOnOutside(open, rootRef, menuRef, setOpen)

  const onKeyDown = (e: KeyboardEvent) => {
    const keys = { button: buttonRef.current, menu: menuRef.current, setOpen }
    if (open) {
      handleOpenKey(e, keys)
    } else {
      openOnArrowDown(e, keys)
    }
  }

  const choose = (action: () => void) => () => {
    setOpen(false)
    action()
  }

  return (
    // The keydown handler only routes keys from the button and menu items inside this wrapper.
    // oxlint-disable-next-line jsx-a11y/no-static-element-interactions
    <div ref={rootRef} onKeyDown={onKeyDown}>
      <button
        ref={buttonRef}
        type="button"
        aria-label="Профиль"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        onClick={() => setOpen((v) => !v)}
        className={TRIGGER}
      >
        <ProfileIcon />
      </button>
      <UserMenuPanel
        open={open}
        menuId={menuId}
        menuRef={menuRef}
        email={email}
        isAdmin={isAdmin}
        switchLabel={switchLabel}
        onSwitch={choose(onSwitch)}
        onLogout={choose(logout)}
      />
    </div>
  )
}
