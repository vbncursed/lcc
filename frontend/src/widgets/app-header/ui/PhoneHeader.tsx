import { BrandCaption, Logo } from '@/shared/ui'

import type { HeaderProps } from './header-props'

import { AdminTabs } from './AdminTabs'
import { UserMenu } from './UserMenu'

export function PhoneHeader(p: HeaderProps) {
  return (
    <>
      <header className="relative flex items-center justify-between gap-2 px-4 py-2">
        <Logo small />
        <div className="flex items-center gap-2">
          {p.themeButton}
          {p.authenticated && (
            <UserMenu
              email={p.email}
              isAdmin={p.isAdmin}
              switchLabel={p.switchLabel}
              onSwitch={p.onSwitch}
            />
          )}
        </div>
      </header>
      <BrandCaption />
      {p.showTabs && <AdminTabs className="px-4 pb-3" />}
    </>
  )
}
