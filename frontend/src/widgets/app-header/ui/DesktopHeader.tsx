import { LogoutButton } from '@/features/auth-logout'
import { Brand, Button, Vsep } from '@/shared/ui'

import type { HeaderProps } from './header-props'

import { AdminTabs } from './AdminTabs'

function Account(p: HeaderProps) {
  return (
    <>
      <span className="max-w-56 truncate text-sm text-text" title={p.email}>
        {p.email}
      </span>
      <Vsep />
      {p.isAdmin && (
        <Button size="touch" onClick={p.onSwitch}>
          {p.switchLabel}
        </Button>
      )}
      <LogoutButton />
    </>
  )
}

export function DesktopHeader(p: HeaderProps) {
  return (
    <>
      <header className="flex flex-wrap items-center gap-x-4 gap-y-2 px-6 py-4">
        <Brand />
        <div className="ml-auto flex shrink-0 items-center gap-4">
          {p.aside && <span className="text-sm text-muted">{p.aside}</span>}
          {p.aside && p.authenticated && <Vsep />}
          {p.authenticated && <Account {...p} />}
          {p.themeButton}
        </div>
      </header>
      {p.showTabs && <AdminTabs className="px-6 pb-3" />}
    </>
  )
}
