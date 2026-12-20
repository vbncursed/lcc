import { useId } from 'react'

import type { Download } from '@/entities/download'

import { cn, formatBytes, formatDateTime, useIsPhone } from '@/shared/lib'
import { Banner, Button } from '@/shared/ui'

import { FILE_FAILED_SHORT, useDownloadFile, type FileResult } from '../model/use-download-file'

function DownloadIcon() {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 20 20"
      width="16"
      height="16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M10 3v10M6 9l4 4 4-4M4 16h12" />
    </svg>
  )
}

/** A table cell is narrow: the full text stays in the tooltip and for screen readers. */
function Failure({ result, phone }: { result: NonNullable<FileResult>; phone: boolean }) {
  if (phone || !result.retry) {
    return result.message
  }
  return (
    <span title={result.message}>
      <span aria-hidden="true">{FILE_FAILED_SHORT}</span>
      <span className="sr-only">{result.message}</span>
    </span>
  )
}

const buttonClass = (phone: boolean, pending: boolean) =>
  cn(
    'gap-2 transition-[color,background-color,border-color,transform,opacity]',
    phone && 'w-full',
    pending && 'cursor-wait disabled:cursor-wait',
  )

function label(download: Download, phone: boolean, pending: boolean) {
  if (pending) {
    return 'Готовим файл…'
  }
  return phone ? `Скачать файл, ${formatBytes(download.sizeBytes)}` : 'Скачать файл'
}

/** Downloads the stored workbook; disabled with a hint once the retention period is over. */
export function DownloadFileButton({ download }: { download: Download }) {
  const phone = useIsPhone()
  const goneId = useId()
  const { mutate, isPending, data: result } = useDownloadFile()
  // The button is disabled while pending, so a click never starts a second request.
  const run = () => mutate(download.id)
  return (
    <div className="flex flex-col items-start gap-2 max-md:items-stretch">
      <Button
        size="touch"
        disabled={!download.fileAvailable || isPending}
        aria-label={`Скачать файл: ${download.userEmail}, ${formatDateTime(download.createdAt)}`}
        aria-describedby={download.fileAvailable ? undefined : goneId}
        aria-busy={isPending || undefined}
        className={buttonClass(phone, isPending)}
        onClick={run}
      >
        <DownloadIcon />
        {label(download, phone, isPending)}
      </Button>
      {!download.fileAvailable && (
        <span id={goneId} className="text-xs leading-4 text-muted">
          Срок хранения истёк
        </span>
      )}
      {result && (
        <Banner onRetry={result.retry ? run : undefined}>
          <Failure result={result} phone={phone} />
        </Banner>
      )}
    </div>
  )
}
