import { useNavigate } from 'react-router'

import { useSessionStore } from '@/entities/session'

export function useLogout(): () => void {
  const signOut = useSessionStore((s) => s.signOut)
  const navigate = useNavigate()
  return () => {
    void (async () => {
      await signOut()
      // Going to /login ourselves keeps the guard from remembering this page for the next user.
      await navigate('/login', { replace: true })
    })()
  }
}
