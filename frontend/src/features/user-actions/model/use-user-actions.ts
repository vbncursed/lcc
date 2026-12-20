import { useMutation } from '@tanstack/react-query'

import { invalidateUsers } from '@/entities/user'
import { resetPassword, rethrow, setActive, type ApiProblem, type UserDto } from '@/shared/api'

export function useToggleActive() {
  return useMutation<UserDto, ApiProblem, { id: string; active: boolean }>({
    mutationFn: async ({ id, active }) =>
      (await setActive({ path: { id }, body: { active }, throwOnError: true }).catch(rethrow)).data,
    onSuccess: invalidateUsers,
  })
}

export function useResetPassword() {
  return useMutation<void, ApiProblem, { id: string; password: string }>({
    mutationFn: async ({ id, password }) => {
      await resetPassword({
        path: { id },
        body: { new_password: password },
        throwOnError: true,
      }).catch(rethrow)
    },
    // The new password lives in the variables: do not keep them around.
    gcTime: 0,
    onSuccess: invalidateUsers,
  })
}
