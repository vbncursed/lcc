import type { DownloadDto, SummaryDto } from '@/shared/api'

export type Download = {
  id: string
  userId: string
  userEmail: string
  createdAt: string
  catalogVersion: number
  params: Readonly<Record<string, unknown>>
  fileName: string
  sizeBytes: number
  fileAvailable: boolean
}
export type DownloadsPage = { items: Download[]; total: number }
export type DownloadsFilter = { userId: string; query: string; page: number }

export type DownloadSummary = {
  totalDownloads: number
  activeUsers: number
  storedBytes: number
  retentionDays: number
  /** Last 30 days, oldest first. */
  perDay: Array<{ date: string; count: number }>
  topUsers: Array<{ userId: string; userEmail: string; count: number }>
}

export const toDownload = (dto: DownloadDto): Download => ({
  id: dto.id,
  userId: dto.user_id,
  userEmail: dto.user_email,
  createdAt: dto.created_at,
  catalogVersion: dto.catalog_version,
  params: dto.params,
  fileName: dto.file_name,
  sizeBytes: dto.size_bytes,
  fileAvailable: dto.file_available,
})

export const toSummary = (dto: SummaryDto): DownloadSummary => ({
  totalDownloads: dto.total_downloads,
  activeUsers: dto.active_users,
  storedBytes: dto.stored_bytes,
  retentionDays: dto.retention_days,
  perDay: dto.per_day,
  topUsers: dto.top_users.map((u) => ({
    userId: u.user_id,
    userEmail: u.user_email,
    count: u.count,
  })),
})
