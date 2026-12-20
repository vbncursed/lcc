import { lazy, Suspense, type ComponentType } from 'react'
import { Route, Routes } from 'react-router'

import { GuestOnly, RequireAuth, RequireRole } from './guards'

const page = <N extends string>(load: () => Promise<Record<N, ComponentType>>, name: N) =>
  lazy(async () => ({ default: (await load())[name] }))

const LoginPage = page(() => import('@/pages/login'), 'LoginPage')
const CalculatorPage = page(() => import('@/pages/calculator'), 'CalculatorPage')
const MatrixPage = page(() => import('@/pages/matrix'), 'MatrixPage')
const AdminUsersPage = page(() => import('@/pages/admin-users'), 'AdminUsersPage')
const AdminDownloadsPage = page(() => import('@/pages/admin-downloads'), 'AdminDownloadsPage')
const ForbiddenPage = page(() => import('@/pages/forbidden'), 'ForbiddenPage')
const NotFoundPage = page(() => import('@/pages/not-found'), 'NotFoundPage')

// DEV check keeps the page out of production bundles.
const UiKitPage = import.meta.env.DEV ? page(() => import('@/pages/ui-kit'), 'UiKitPage') : null

function PageFallback() {
  return <output className="grid min-h-dvh place-items-center bg-page text-muted">Загрузка…</output>
}

export function AppRoutes() {
  return (
    <Suspense fallback={<PageFallback />}>
      <Routes>
        <Route element={<GuestOnly />}>
          <Route path="/login" element={<LoginPage />} />
        </Route>
        <Route element={<RequireAuth />}>
          {/* Placeholders: the real pages arrive in later tasks. */}
          <Route path="/" element={<CalculatorPage />} />
          <Route path="/matrix" element={<MatrixPage />} />
          <Route element={<RequireRole required="admin" />}>
            <Route path="/admin/users" element={<AdminUsersPage />} />
            <Route path="/admin/downloads" element={<AdminDownloadsPage />} />
          </Route>
        </Route>
        <Route path="/forbidden" element={<ForbiddenPage />} />
        {UiKitPage && <Route path="/ui-kit" element={<UiKitPage />} />}
        <Route path="*" element={<NotFoundPage />} />
      </Routes>
    </Suspense>
  )
}
