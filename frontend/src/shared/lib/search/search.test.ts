import { describe, expect, it } from 'vitest'

import { missingChars, searchHint, searchQuery } from './search'

describe('search', () => {
  it('counts characters, not bytes', () => {
    expect(searchQuery('яя')).toBe('')
    expect(searchQuery(' яяя ')).toBe('яяя')
    expect(missingChars('яя')).toBe(1)
    expect(missingChars('')).toBe(0)
  })

  it('hints how much is missing or where the search looks', () => {
    expect(searchHint('a', 'выгрузок')).toBe('Введите ещё 2 символа: поиск начинается с 3.')
    expect(searchHint('', 'выгрузок')).toBe('Ищет среди всех выгрузок, от 3 символов.')
  })
})
