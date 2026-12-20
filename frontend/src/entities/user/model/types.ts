import type { UserDto } from '@/shared/api'

export type UserRole = 'user' | 'admin'
export type User = {
  id: string
  email: string
  role: UserRole
  createdAt: string
  active: boolean
  /** null while the downloads service is unavailable. */
  downloadsCount: number | null
}
export type UsersPage = { items: User[]; total: number }
export type UserFilter = { query: string; role: UserRole | 'all' }

export const ROLE_LABEL: Record<UserRole, string> = {
  user: 'Пользователь',
  admin: 'Администратор',
}

export const toUser = (dto: UserDto): User => ({
  id: dto.id,
  email: dto.email,
  // Any role other than admin is shown as a plain user.
  role: dto.role === 'admin' ? 'admin' : 'user',
  createdAt: dto.created_at,
  active: dto.active,
  downloadsCount: dto.downloads_count ?? null,
})
