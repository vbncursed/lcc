import { useMutation } from '@tanstack/react-query'

import { invalidateUsers, type UserRole } from '@/entities/user'
import { createUser, rethrow, type ApiProblem, type UserDto } from '@/shared/api'

export type NewUser = { email: string; role: UserRole; password: string }

export function useCreateUser() {
  return useMutation<UserDto, ApiProblem, NewUser>({
    mutationFn: async (body) =>
      (await createUser({ body, throwOnError: true }).catch(rethrow)).data,
    // The temporary password lives in the variables: do not keep them around.
    gcTime: 0,
    onSuccess: invalidateUsers,
  })
}
