import { describe, expect, it } from 'vitest'

import { readClaims } from './jwt'

const b64url = (value: object) =>
  btoa(JSON.stringify(value)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '')
const utf8b64url = (value: object) =>
  btoa(String.fromCodePoint(...new TextEncoder().encode(JSON.stringify(value))))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '')
const token = (claims: object) => `${b64url({ alg: 'HS256' })}.${b64url(claims)}.sig`

describe('readClaims', () => {
  it('reads the admin role', () => {
    expect(readClaims(token({ sub: '1', role: 'admin' }))?.role).toBe('admin')
  })

  it('reads the user role', () => {
    expect(readClaims(token({ sub: '1', role: 'user' }))?.role).toBe('user')
  })

  it('treats a missing or unknown role as user', () => {
    expect(readClaims(token({ sub: '1' }))?.role).toBe('user')
    expect(readClaims(token({ role: 'root' }))?.role).toBe('user')
  })

  it('returns null for garbage', () => {
    expect(readClaims('garbage')).toBeNull()
    expect(readClaims('a.%%%.c')).toBeNull()
    expect(readClaims(`a.${btoa('"str"')}.c`)).toBeNull()
  })

  it('reads the email claim, null when missing or not a string', () => {
    expect(readClaims(token({ email: 'a@b.co' }))?.email).toBe('a@b.co')
    expect(readClaims(token({ role: 'user' }))?.email).toBeNull()
    expect(readClaims(token({ email: 5 }))?.email).toBeNull()
  })

  it('reads the sub claim as userId, null when missing or not a string', () => {
    expect(readClaims(token({ sub: 'u-1' }))?.userId).toBe('u-1')
    expect(readClaims(token({ role: 'user' }))?.userId).toBeNull()
    expect(readClaims(token({ sub: 5 }))?.userId).toBeNull()
  })

  it('decodes a non-ASCII email as UTF-8', () => {
    const jwt = `${b64url({ alg: 'HS256' })}.${utf8b64url({ email: 'иван@пример.рф' })}.sig`
    expect(readClaims(jwt)?.email).toBe('иван@пример.рф')
  })
})
