export const GAP = 'gap'
type PageItem = number | typeof GAP

/** Page numbers around the current one: 1 … 5 [6] 7 … N. A single hidden page is shown, not elided. */
export function pageWindow(page: number, count: number): PageItem[] {
  const wanted = new Set([1, count, page - 1, page, page + 1])
  if (page <= 2) {
    wanted.add(2).add(3)
  }
  if (page >= count - 1) {
    wanted.add(count - 1).add(count - 2)
  }
  const pages = [...wanted].filter((p) => p >= 1 && p <= count).toSorted((a, b) => a - b)
  return pages.flatMap((p, i) => {
    const prev = pages[i - 1]
    if (prev === undefined || p - prev === 1) {
      return [p]
    }
    return p - prev === 2 ? [prev + 1, p] : [GAP, p]
  })
}
