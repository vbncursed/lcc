import { NavLink } from 'react-router'

import { cn } from '@/shared/lib'

const TABS = [
  { to: '/admin/users', label: 'Пользователи' },
  { to: '/admin/downloads', label: 'Скачивания' },
]

const TAB = [
  'inline-flex h-11 items-center rounded-full border border-transparent px-4 text-sm leading-5',
  'font-semibold text-button-text hover:bg-selected md:h-9',
  'transition-[color,background-color,transform] duration-150 ease-out active:scale-[0.98]',
  'motion-reduce:active:scale-100',
  'aria-[current=page]:bg-pill-selected aria-[current=page]:text-on-pill-selected',
  'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-field-border-active',
].join(' ')

/** Sections of the admin area; shown only inside it. */
export function AdminTabs({ className }: { className?: string }) {
  return (
    <nav aria-label="Разделы администрирования" className={cn('flex gap-2', className)}>
      {TABS.map((t) => (
        <NavLink key={t.to} to={t.to} className={TAB}>
          {t.label}
        </NavLink>
      ))}
    </nav>
  )
}
