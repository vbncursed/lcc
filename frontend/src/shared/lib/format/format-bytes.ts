import { formatInteger } from './format-number'

const KIB = 1024

/** Size in Russian units: «310 КБ», «412 МБ». */
export function formatBytes(bytes: number): string {
  if (bytes < KIB) {
    return `${formatInteger(bytes)} Б`
  }
  if (bytes < KIB * KIB) {
    return `${formatInteger(bytes / KIB)} КБ`
  }
  return `${formatInteger(bytes / (KIB * KIB))} МБ`
}
