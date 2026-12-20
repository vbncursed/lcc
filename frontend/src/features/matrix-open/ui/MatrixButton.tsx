import { useNavigate } from 'react-router'

import { Button } from '@/shared/ui'

export function MatrixButton({ className }: { className?: string }) {
  const navigate = useNavigate()
  return (
    <Button size="touch" className={className} onClick={() => void navigate('/matrix')}>
      Матрица применения ПАТ
    </Button>
  )
}
