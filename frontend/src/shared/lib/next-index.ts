const KEYS = {
  vertical: ['ArrowDown', 'ArrowUp'],
  horizontal: ['ArrowRight', 'ArrowLeft'],
} as const

/** Index to focus after an arrow, Home or End key, wrapping around; undefined for other keys. */
export function nextIndex(
  key: string,
  at: number,
  last: number,
  axis: keyof typeof KEYS,
): number | undefined {
  const [forward, back] = KEYS[axis]
  if (key === forward) {
    return at >= last ? 0 : at + 1
  }
  if (key === back) {
    return at <= 0 ? last : at - 1
  }
  if (key === 'Home') {
    return 0
  }
  return key === 'End' ? last : undefined
}
