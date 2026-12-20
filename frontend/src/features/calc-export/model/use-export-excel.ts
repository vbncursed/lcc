import { useMutation } from '@tanstack/react-query'

import type { Payload } from '@/entities/form-schema'

import { export_, toApiProblem, UNAVAILABLE_MESSAGE, type ApiProblem } from '@/shared/api'
import { fileNameFrom, saveBlob } from '@/shared/lib'

export const EXPORT_UNAVAILABLE_MESSAGE = 'Выгрузка недоступна для этой версии справочника.'

function bannerFor(problem: ApiProblem): string {
  if (problem.status === 422) {
    return EXPORT_UNAVAILABLE_MESSAGE
  }
  return problem.message
}

/** Resolves to a field problem, a banner message, or null after saving the file. */
export function useExportExcel() {
  return useMutation({
    mutationFn: async (params: Payload): Promise<ApiProblem | string | null> => {
      const { data, error, response } = await export_({ body: { params }, parseAs: 'blob' })
      if (!data) {
        const problem = toApiProblem(error, response?.status ?? 0)
        return problem.field ? problem : bannerFor(problem)
      }
      if (!(data instanceof Blob) || data.size === 0) {
        return UNAVAILABLE_MESSAGE
      }
      saveBlob(data, fileNameFrom(response?.headers.get('Content-Disposition') ?? null))
      return null
    },
  })
}
