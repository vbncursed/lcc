import { describe, expect, it } from 'vitest'

import { fileNameFrom } from './file-name'

const today = new Date('2026-10-26T10:00:00Z')

describe('fileNameFrom', () => {
  it.each([
    ['attachment; filename="lcc-2026-10-26.xlsx"', 'lcc-2026-10-26.xlsx'],
    ["attachment; filename*=UTF-8''%D0%A1%D0%96%D0%A6.xlsx", 'СЖЦ.xlsx'],
    ['attachment; filename=plain.xlsx', 'plain.xlsx'],
    ['attachment; filename="../../etc/passwd"', 'passwd'],
    ['attachment; filename="a\\b.xlsx"', 'b.xlsx'],
    ["attachment; filename*=UTF-8''..%2F..%2Fevil.xlsx", 'evil.xlsx'],
    ['attachment; filename="a\u0000b\u007F.xlsx"', 'ab.xlsx'],
    ['attachment; filename=".."', 'lcc-2026-10-26.xlsx'],
    ['attachment; filename="."', 'lcc-2026-10-26.xlsx'],
    ['attachment; filename="../"', 'lcc-2026-10-26.xlsx'],
    ['attachment', 'lcc-2026-10-26.xlsx'],
    [null, 'lcc-2026-10-26.xlsx'],
    ['attachment; filename=""', 'lcc-2026-10-26.xlsx'],
  ])('%s -> %s', (header, expected) => {
    expect(fileNameFrom(header, today)).toBe(expected)
  })
})
