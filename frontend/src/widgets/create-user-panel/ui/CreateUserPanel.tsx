import { useState } from 'react'

import { CreateUserForm } from '@/features/user-create'
import { Card } from '@/shared/ui'

export function CreateUserPanel() {
  const [created, setCreated] = useState<string | null>(null)
  return (
    <Card className="max-w-[440px] flex-[1_1_340px]">
      <Card.Head align="start">Новый пользователь</Card.Head>
      <Card.Body className="flex flex-col gap-4">
        {created && (
          <output
            className={[
              'flex flex-col gap-1 rounded-control border border-border p-3 text-sm leading-5',
              'text-text',
            ].join(' ')}
          >
            <p>Пользователь создан. Передайте ему пароль лично.</p>
            <p className="wrap-anywhere text-muted">{created}</p>
          </output>
        )}
        <CreateUserForm onCreated={setCreated} />
      </Card.Body>
    </Card>
  )
}
