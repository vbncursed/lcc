import { AppHeader } from '@/widgets/app-header'
import { DownloadsDashboard } from '@/widgets/downloads-dashboard'

export function AdminDownloadsPage() {
  return (
    <div className="min-h-dvh bg-page">
      <AppHeader />
      <main className="px-4 pb-6 md:px-6">
        <h1 className="sr-only">Скачивания</h1>
        <DownloadsDashboard />
      </main>
    </div>
  )
}
