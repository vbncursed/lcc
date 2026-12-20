import { AppHeader } from '@/widgets/app-header'
import { CreateUserPanel } from '@/widgets/create-user-panel'
import { UsersTable } from '@/widgets/users-table'

export function AdminUsersPage() {
  return (
    <div className="min-h-dvh bg-page">
      <AppHeader />
      <main className="flex flex-wrap items-start gap-4 px-6 pb-6">
        <h1 className="sr-only">Управление пользователями</h1>
        <CreateUserPanel />
        <UsersTable />
      </main>
    </div>
  )
}
