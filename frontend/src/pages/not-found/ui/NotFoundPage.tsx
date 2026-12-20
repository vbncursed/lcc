import { useNavigate } from 'react-router'

import { Button, Card, CenteredPage } from '@/shared/ui'

export function NotFoundPage() {
  const navigate = useNavigate()
  return (
    <CenteredPage>
      <Card className="w-full max-w-[420px]">
        <Card.Head as="h1">Страница не найдена</Card.Head>
        <Card.Body className="flex flex-col gap-4 text-text">
          <p>Такого адреса нет. Проверьте ссылку или вернитесь к расчёту.</p>
          <Button size="touch" onClick={() => void navigate('/')}>
            К калькулятору
          </Button>
        </Card.Body>
      </Card>
    </CenteredPage>
  )
}
