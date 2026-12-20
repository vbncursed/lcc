import { useMutation } from '@tanstack/react-query'

import { useSessionStore } from '@/entities/session'
import { login, toApiProblem, type ApiProblem } from '@/shared/api'

export type LoginValues = { email: string; password: string }

export function useLogin() {
  const signIn = useSessionStore((s) => s.signIn)
  return useMutation({
    mutationFn: async (body: LoginValues): Promise<ApiProblem | null> => {
      const { data, error } = await login({ body })
      if (!data) {
        return toApiProblem(error)
      }
      signIn(data.access_token)
      // An unreadable token leaves the session anonymous: say so instead of doing nothing.
      return useSessionStore.getState().status === 'authenticated' ? null : toApiProblem({}, 502)
    },
  })
}
