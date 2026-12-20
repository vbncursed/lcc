const REVOKE_DELAY_MS = 1000

/** Hands a blob to the browser as a file download. */
export function saveBlob(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = name
  document.body.append(link)
  link.click()
  link.remove()
  // Some browsers cancel the download when the URL is revoked synchronously.
  setTimeout(() => URL.revokeObjectURL(url), REVOKE_DELAY_MS)
}
