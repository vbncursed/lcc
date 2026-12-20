import { Button } from '@/shared/ui'

import { useLogout } from '../model/use-logout'

export function LogoutButton() {
  return (
    <Button size="touch" onClick={useLogout()}>
      Выйти
    </Button>
  )
}
