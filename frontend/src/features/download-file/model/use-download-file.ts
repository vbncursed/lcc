import { useMutation } from '@tanstack/react-query'

import { downloadFile, toApiProblem } from '@/shared/api'
import { fileNameFrom, saveBlob } from '@/shared/lib'

const FILE_EXPIRED_MESSAGE = 'Срок хранения файла истёк'
const FILE_MISSING_MESSAGE = 'Файл не найден'
const FILE_FAILED_MESSAGE =
  'Не удалось получить файл. Повторите попытку: если ошибка остаётся, файл мог быть удалён по сроку хранения.'

/** The retryable failure in a few words, for a narrow table cell. */
export const FILE_FAILED_SHORT = 'Не удалось скачать'

const MESSAGES: Record<number, string> = { 410: FILE_EXPIRED_MESSAGE, 404: FILE_MISSING_MESSAGE }

/** Failure text, or null when the file was handed to the browser. 410 and 404 are final. */
export type FileResult = { message: string; retry: boolean } | null

export function useDownloadFile() {
  return useMutation({
    mutationFn: async (id: string): Promise<FileResult> => {
      const { data, error, response } = await downloadFile({ path: { id }, parseAs: 'blob' })
      if (!(data instanceof Blob) || data.size === 0) {
        const status = toApiProblem(error, response?.status ?? 0).status
        const message = MESSAGES[status]
        return message ? { message, retry: false } : { message: FILE_FAILED_MESSAGE, retry: true }
      }
      saveBlob(data, fileNameFrom(response?.headers.get('Content-Disposition') ?? null))
      return null
    },
  })
}
