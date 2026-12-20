import { useNavigate } from 'react-router'

import { Button, Card, CenteredPage } from '@/shared/ui'
import { AppHeader } from '@/widgets/app-header'

export function ForbiddenPage() {
  const navigate = useNavigate()
  return (
    <CenteredPage header={<AppHeader />}>
      <Card className="w-full max-w-[420px]">
        <Card.Head as="h1">Нет доступа</Card.Head>
        <Card.Body className="flex flex-col gap-4 text-text">
          <p>
            У вашей учётной записи нет прав на этот раздел. Раздел «Администрирование» доступен
            только администраторам.
          </p>
          <Button size="touch" onClick={() => void navigate('/')}>
            К калькулятору
          </Button>
        </Card.Body>
      </Card>
    </CenteredPage>
  )
}
