import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { TextField } from './TextField'

describe('TextField', () => {
  it('связывает подпись и поле', () => {
    render(<TextField label="Название" />)
    expect(screen.getByLabelText('Название')).toBeInstanceOf(HTMLInputElement)
  })

  it('при error ставит aria-invalid и выводит текст', () => {
    render(<TextField label="Название" error="Обязательное поле" />)
    const input = screen.getByLabelText('Название')
    expect(input).toHaveAttribute('aria-invalid', 'true')
    expect(input).toHaveAccessibleDescription('Обязательное поле')
    expect(input).toHaveClass('border-error', 'ring-error')
    expect(screen.getByText('Обязательное поле')).toHaveClass('text-error')
  })

  it('hint попадает в aria-describedby', () => {
    render(<TextField label="Название" hint="Не более 50 символов" />)
    expect(screen.getByLabelText('Название')).toHaveAccessibleDescription('Не более 50 символов')
  })

  it('props не перекрывают aria-invalid и aria-describedby', () => {
    const forced = { 'aria-invalid': false, 'aria-describedby': 'x' } as const
    render(<TextField label="Название" error="Обязательное поле" {...forced} />)
    const input = screen.getByLabelText('Название')
    expect(input).toHaveAttribute('aria-invalid', 'true')
    expect(input).toHaveAccessibleDescription('Обязательное поле')
  })
})

describe('TextField hideLabel', () => {
  it('keeps the accessible name but hides the label visually', () => {
    render(<TextField label="Поиск" hideLabel />)
    expect(screen.getByLabelText('Поиск')).toBeInTheDocument()
    expect(screen.getByText('Поиск')).toHaveClass('sr-only')
  })
})

describe('TextField trailing', () => {
  it('renders the slot next to the input and keeps the label and hint wiring', () => {
    render(
      <TextField label="Пароль" hint="Подсказка" trailing={<button type="button">Глаз</button>} />,
    )
    const input = screen.getByLabelText('Пароль')
    expect(screen.getByRole('button', { name: 'Глаз' })).toBeInTheDocument()
    expect(input).toHaveClass('pr-13')
    expect(input).toHaveAccessibleDescription('Подсказка')
  })

  it('appends describedBy without letting aria-describedby override it', () => {
    render(
      <>
        <p id="extra">Дополнительно</p>
        <TextField label="Поле" hint="Подсказка" describedBy="extra" />
      </>,
    )
    expect(screen.getByLabelText('Поле')).toHaveAccessibleDescription('Подсказка Дополнительно')
  })

  it('keeps label, control and one notes wrapper (hint then error) as the only children', () => {
    render(<TextField id="x" label="Название" hint="Подсказка" error="Ошибка" />)
    const root = screen.getByLabelText('Название').closest('div')!.parentElement!
    expect(root.children).toHaveLength(3)
    const notes = root.children[2]!
    expect([...notes.children].map((c) => c.id)).toEqual(['x-hint', 'x-error'])
    expect(screen.getByLabelText('Название')).toHaveAttribute('aria-describedby', 'x-hint x-error')
  })

  it('renders no notes wrapper without hint and error', () => {
    render(<TextField label="Название" />)
    expect(screen.getByLabelText('Название').closest('div')!.parentElement!.children).toHaveLength(
      2,
    )
  })
})
