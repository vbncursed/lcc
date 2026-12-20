import { useId, useState, type FormEvent } from 'react'

import { Button } from '../Button'
import { TextField } from '../TextField'

type Props = { page: number; count: number; phone: boolean; onChange: (page: number) => void }

export function PageJump({ page, count, phone, onChange }: Props) {
  const [value, setValue] = useState('')
  const [invalid, setInvalid] = useState(false)
  const errorId = useId()

  const submit = (e: FormEvent) => {
    e.preventDefault()
    const n = Number(value)
    if (value.trim() === '' || !Number.isInteger(n) || n < 1 || n > count) {
      setInvalid(true)
      return
    }
    setInvalid(false)
    setValue('')
    onChange(n)
  }

  return (
    <div className="flex flex-col gap-1">
      <form
        aria-label="Перейти к странице"
        onSubmit={submit}
        noValidate
        className="flex items-center justify-center gap-2"
      >
        <span aria-hidden="true" className="text-xs leading-4 text-muted">
          {phone ? 'Перейти к' : 'Страница'}
        </span>
        <div className="w-20">
          <TextField
            label="Номер страницы"
            hideLabel
            type="number"
            min={1}
            max={count}
            inputMode="numeric"
            placeholder={String(page)}
            value={value}
            describedBy={invalid ? errorId : undefined}
            onChange={(e) => {
              setValue(e.target.value)
              setInvalid(false)
            }}
          />
        </div>
        {!phone && (
          <span aria-hidden="true" className="text-xs leading-4 text-muted">
            из {count}
          </span>
        )}
        <Button type="submit" size="touch">
          Перейти
        </Button>
      </form>
      {invalid && (
        <p id={errorId} role="alert" className="text-xs leading-4 text-error">
          Введите номер от 1 до {count}
        </p>
      )}
    </div>
  )
}
