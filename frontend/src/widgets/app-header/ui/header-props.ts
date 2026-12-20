import type { ReactNode } from 'react'

/** What both layouts of the header show; computed once in `AppHeader`. */
export type HeaderProps = {
  aside?: ReactNode
  email: string
  authenticated: boolean
  isAdmin: boolean
  showTabs: boolean
  switchLabel: string
  onSwitch: () => void
  themeButton: ReactNode
}
