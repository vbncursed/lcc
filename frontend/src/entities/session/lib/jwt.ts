export type Role = 'user' | 'admin'
export type Claims = { role: Role; email: string | null; userId: string | null }

const decodeBase64Url = (value: string) =>
  new TextDecoder().decode(
    Uint8Array.from(
      atob(value.replaceAll('-', '+').replaceAll('_', '/')),
      (c) => c.codePointAt(0) ?? 0,
    ),
  )

const stringClaim = (claims: object, key: string): string | null => {
  const value: unknown = Reflect.get(claims, key)
  return typeof value === 'string' ? value : null
}

const parseClaims = (payload: string): Claims | null => {
  const claims: unknown = JSON.parse(decodeBase64Url(payload))
  if (typeof claims !== 'object' || claims === null) {
    return null
  }
  return {
    role: stringClaim(claims, 'role') === 'admin' ? 'admin' : 'user',
    email: stringClaim(claims, 'email'),
    userId: stringClaim(claims, 'sub'),
  }
}

// UI hint only: the signature is not checked here, the gateway is the authority.
export function readClaims(accessToken: string): Claims | null {
  const payload = accessToken.split('.')[1]
  if (!payload) {
    return null
  }
  try {
    return parseClaims(payload)
  } catch {
    return null
  }
}
