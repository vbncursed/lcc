import type { Payload } from '@/entities/form-schema'
import type { ApiProblem } from '@/shared/api'

import { cn } from '@/shared/lib'
import { Button } from '@/shared/ui'

import { useExportExcel } from '../model/use-export-excel'

type ExportButtonProps = {
  getPayload: () => Payload | null
  onResult: (message: string | null) => void
  onProblem?: (problem: ApiProblem) => void
  className?: string
}

export function ExportButton({ getPayload, onResult, onProblem, className }: ExportButtonProps) {
  const { mutate, isPending } = useExportExcel()
  const run = () => {
    if (isPending) {
      return
    }
    const payload = getPayload()
    if (payload) {
      mutate(payload, {
        onSuccess: (result) => {
          if (result && typeof result !== 'string') {
            if (onProblem) {
              onProblem(result)
            } else {
              onResult(result.message)
            }
          } else {
            onResult(result)
          }
        },
      })
    }
  }
  return (
    <>
      <Button
        size="touch"
        aria-disabled={isPending || undefined}
        aria-busy={isPending || undefined}
        className={cn('aria-disabled:cursor-not-allowed aria-disabled:opacity-50', className)}
        onClick={run}
      >
        Скачать Excel
      </Button>
      {isPending && <output className="sr-only">Готовим файл…</output>}
    </>
  )
}
