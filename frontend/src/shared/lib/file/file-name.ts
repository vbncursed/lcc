const unquote = (value: string) => value.trim().replace(/^"(.*)"$/, '$1')

function decode(value: string): string {
  try {
    return decodeURIComponent(value)
  } catch {
    return value
  }
}

const isPrintable = (char: string) => {
  const code = char.charCodeAt(0)
  return code > 31 && code !== 127
}

// Strips directories and control characters so a server-provided name
// cannot escape the download folder.
function sanitize(name: string): string {
  const base = Array.from(name.split(/[/\\]/).pop() ?? '')
    .filter(isPrintable)
    .join('')
    .trim()
  return base === '.' || base === '..' ? '' : base
}

export function fileNameFrom(header: string | null, today = new Date()): string {
  const extended = header?.match(/filename\*\s*=\s*[^']*'[^']*'([^;]+)/i)?.[1]
  const plain = header?.match(/filename\s*=\s*("[^"]*"|[^;]+)/i)?.[1]
  let raw = plain ? unquote(plain) : ''
  if (extended) {
    raw = decode(unquote(extended))
  }
  return sanitize(raw) || `lcc-${today.toISOString().slice(0, 10)}.xlsx`
}
