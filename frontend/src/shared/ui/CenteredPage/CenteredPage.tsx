import type { ReactNode } from 'react'

type CenteredPageProps = { children: ReactNode; header?: ReactNode }

export function CenteredPage({ children, header }: CenteredPageProps) {
  return (
    <div className="flex min-h-dvh flex-col bg-page">
      {header}
      <main className="grid flex-1 place-items-center p-4">{children}</main>
    </div>
  )
}
