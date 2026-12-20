const LOWER = 'abcdefghjkmnpqrstuvwxyz'
const UPPER = LOWER.toUpperCase()
const DIGITS = '23456789'
const GROUP = 6
const GROUPS = 3

// Unbiased integer in [0, n): bytes above the largest multiple of n are rejected.
function randomInt(n: number): number {
  const limit = 256 - (256 % n)
  for (;;) {
    const [byte = 255] = crypto.getRandomValues(new Uint8Array(1))
    if (byte < limit) {
      return byte % n
    }
  }
}

const pick = (set: string) => set.charAt(randomInt(set.length))

/** Format xxxxxx-xxxxxx-xxxxxx with one uppercase letter and one digit; entropy ≈ 88 bits. */
export function generatePassword(): string {
  const size = GROUP * GROUPS
  const chars = Array.from({ length: size }, () => pick(LOWER))
  // Equivalent to a partial Fisher-Yates: an ordered pair of distinct positions, uniform.
  const upperAt = randomInt(size)
  let digitAt = randomInt(size - 1)
  if (digitAt >= upperAt) {
    digitAt++
  }
  chars[upperAt] = pick(UPPER)
  chars[digitAt] = pick(DIGITS)
  return Array.from({ length: GROUPS }, (_, g) =>
    chars.slice(g * GROUP, (g + 1) * GROUP).join(''),
  ).join('-')
}
