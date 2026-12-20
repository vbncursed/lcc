import { useQuery } from '@tanstack/react-query'

import { CATALOG_STALE_MS, formSchema, rethrow } from '@/shared/api'

import type { FormSchema } from '../model/types'

export function useFormSchema() {
  return useQuery({
    queryKey: ['form-schema'],
    queryFn: async (): Promise<{ schema: FormSchema; version: number }> => {
      const { data } = await formSchema({ throwOnError: true }).catch(rethrow)
      return { schema: data.schema, version: data.version }
    },
    staleTime: CATALOG_STALE_MS,
  })
}
