import { Navigate, Outlet, useLocation } from 'react-router'

import { useSessionStore, type Role } from '@/entities/session'
import { ForbiddenPage } from '@/pages/forbidden'
import { UNAVAILABLE_MESSAGE } from '@/shared/api'
import { Banner } from '@/shared/ui'

// Guards are UX only: the gateway checks the signed token and is the authority.
function Restoring() {
  return <output aria-label="Загрузка" className="grid min-h-dvh place-items-center bg-page" />
}

function Unavailable() {
  const restore = useSessionStore((s) => s.restore)
  return (
    <div className="grid min-h-dvh place-items-center bg-page p-4">
      <Banner onRetry={() => void restore()}>{UNAVAILABLE_MESSAGE}</Banner>
    </div>
  )
}

// Exactly one leading slash, no backslash or control characters.
const isSafePath = (path: string) =>
  path.startsWith('/') &&
  !path.startsWith('//') &&
  !path.split('').some((c) => c === '\\' || c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127)

function returnPath(state: unknown): string {
  const from = typeof state === 'object' && state !== null && 'from' in state ? state.from : null
  return typeof from === 'string' && isSafePath(from) ? from : '/'
}

export function RequireAuth() {
  const status = useSessionStore((s) => s.status)
  const { pathname, search } = useLocation()
  if (status === 'restoring') {
    return <Restoring />
  }
  if (status === 'unavailable') {
    return <Unavailable />
  }
  return status === 'authenticated' ? (
    <Outlet />
  ) : (
    <Navigate to="/login" replace state={{ from: pathname + search }} />
  )
}

export function RequireRole({ required }: { required: Role }) {
  const role = useSessionStore((s) => s.role)
  return role === required ? <Outlet /> : <ForbiddenPage />
}

export function GuestOnly() {
  const status = useSessionStore((s) => s.status)
  const { state } = useLocation()
  if (status === 'restoring') {
    return <Restoring />
  }
  if (status === 'unavailable') {
    return <Unavailable />
  }
  return status === 'authenticated' ? <Navigate to={returnPath(state)} replace /> : <Outlet />
}
