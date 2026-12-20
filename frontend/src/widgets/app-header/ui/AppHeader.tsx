import type { ReactNode } from 'react'

import { useLocation, useNavigate } from 'react-router'

import { useEmail, useSessionStore } from '@/entities/session'
import { useIsPhone, useTheme } from '@/shared/lib'
import { ThemeButton } from '@/shared/ui'

import { DesktopHeader } from './DesktopHeader'
import { PhoneHeader } from './PhoneHeader'

export function AppHeader({ aside }: { aside?: ReactNode }) {
  const phone = useIsPhone()
  const [theme, toggleTheme] = useTheme()
  const navigate = useNavigate()
  const authenticated = useSessionStore((s) => s.status === 'authenticated')
  const isAdmin = useSessionStore((s) => s.role === 'admin')
  const email = useEmail() ?? ''
  const inAdmin = useLocation().pathname.startsWith('/admin')
  const props = {
    aside,
    email,
    authenticated,
    isAdmin,
    showTabs: inAdmin && isAdmin,
    switchLabel: inAdmin ? 'Калькулятор' : 'Администрирование',
    onSwitch: () => void navigate(inAdmin ? '/' : '/admin/users'),
    themeButton: <ThemeButton theme={theme} onToggle={toggleTheme} />,
  }
  return phone ? <PhoneHeader {...props} /> : <DesktopHeader {...props} />
}
