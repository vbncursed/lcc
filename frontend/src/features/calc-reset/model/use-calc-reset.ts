import { calcResultKey } from '@/entities/calc-result'
import { queryClient } from '@/shared/api'

export function useCalcReset(clearForm: () => void) {
  return () => {
    clearForm()
    void queryClient.resetQueries({ queryKey: calcResultKey })
  }
}
