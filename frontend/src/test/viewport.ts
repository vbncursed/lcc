const DESKTOP = 1024
const listeners = new Set<() => void>()
let width = DESKTOP

const REM = 16
const toPx = (value: string, unit: string) => Number(value) * (unit === 'rem' ? REM : 1)

export function matchesQuery(query: string): boolean {
  if (query.startsWith('(prefers-')) {
    return false
  }
  const range = /^\(width\s*<\s*([\d.]+)(px|rem)\)$/.exec(query)
  if (range?.[1] && range[2]) {
    return width < toPx(range[1], range[2])
  }
  const bound = /^\((min|max)-width:\s*([\d.]+)(px|rem)\)$/.exec(query)
  if (bound?.[2] && bound[3]) {
    const limit = toPx(bound[2], bound[3])
    return bound[1] === 'max' ? width <= limit : width >= limit
  }
  throw new Error(`matchMedia stub does not support the query: ${query}`)
}

export function subscribeViewport(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export function setViewportWidth(next: number): void {
  width = next
  for (const listener of listeners) {
    listener()
  }
}

export function resetViewport(): void {
  width = DESKTOP
}
