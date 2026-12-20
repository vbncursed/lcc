import { useEffect } from 'react'
import { useNavigate } from 'react-router'

import type { User } from '@/entities/user'
import type { ApiProblem } from '@/shared/api'

import { useEmail, useUserId } from '@/entities/session'

/** Tells whether a row is the signed-in admin; the id wins, the email is the fallback. */
export function useIsSelf() {
  const userId = useUserId()
  const email = useEmail()
  return (u: User) => (userId ? u.id === userId : u.email.toLowerCase() === email?.toLowerCase())
}

/** A 403 on the list means the account is no longer an admin. */
export function useForbiddenRedirect(error: ApiProblem | null) {
  const navigate = useNavigate()
  const forbidden = error?.status === 403
  useEffect(() => {
    if (forbidden) {
      void navigate('/forbidden', { replace: true })
    }
  }, [forbidden, navigate])
}
