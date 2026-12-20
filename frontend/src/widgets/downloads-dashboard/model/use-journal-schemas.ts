import { useQueries } from '@tanstack/react-query'

import type { Download } from '@/entities/download'

import { CATALOG_STALE_MS, formSchema, rethrow } from '@/shared/api'

import type { FieldLabel } from './params'

export function useJournalSchemas(
  rows: readonly Download[],
): ReadonlyMap<number, readonly FieldLabel[]> {
  const versions = [...new Set(rows.map((row) => row.catalogVersion))]
  const queries = useQueries({
    queries: versions.map((version) => ({
      queryKey: ['form-schema', version],
      queryFn: async () => {
        const { data } = await formSchema({ query: { version }, throwOnError: true }).catch(rethrow)
        if (data.version !== version) {
          throw new Error('Catalog returned a different version')
        }
        return data.schema.fields
      },
      staleTime: CATALOG_STALE_MS,
    })),
  })
  return new Map(
    versions.flatMap((version, index) => {
      const fields = queries[index]?.data
      return fields ? [[version, fields] as const] : []
    }),
  )
}
