import { QueryClientProvider } from '@tanstack/react-query'
import { MotionConfig } from 'motion/react'
import { useEffect, type ReactNode } from 'react'

import { useSessionStore } from '@/entities/session'
import { queryClient } from '@/shared/api'

export function AppProviders({ children }: { children: ReactNode }) {
  const restore = useSessionStore((s) => s.restore)
  useEffect(() => {
    void restore()
  }, [restore])
  return (
    <MotionConfig reducedMotion="user">
      <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
    </MotionConfig>
  )
}
