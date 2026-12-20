import { LoginForm } from '@/features/auth-login'
import { useIsPhone, useTheme } from '@/shared/lib'
import { Brand, BrandCaption, Card, Logo, ThemeButton } from '@/shared/ui'

export function LoginPage() {
  const [theme, toggle] = useTheme()
  const phone = useIsPhone()

  return (
    <div className="flex min-h-dvh flex-col bg-page text-text">
      <header className="flex items-center justify-between px-4 py-3">
        {phone ? <Logo small /> : <Brand />}
        <ThemeButton theme={theme} onToggle={toggle} />
      </header>
      {phone && <BrandCaption />}
      <main className="grid flex-1 place-items-center p-4">
        <Card className="w-full max-w-[420px]">
          <Card.Head as="h1">Вход</Card.Head>
          <Card.Body>
            <LoginForm />
          </Card.Body>
        </Card>
      </main>
    </div>
  )
}
