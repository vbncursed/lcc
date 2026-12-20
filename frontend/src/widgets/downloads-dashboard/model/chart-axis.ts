/** A round upper bound for the axis; always even so the middle label is a whole number. */
export function axisTop(max: number): number {
  if (max <= 8) {
    return 8
  }
  const step = Math.max(2, 10 ** Math.floor(Math.log10(max)) / 5)
  return Math.ceil(max / step) * step
}
