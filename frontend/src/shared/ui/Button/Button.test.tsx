import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'

import { Button } from './Button'

describe('Button', () => {
  it('вызывает onClick', async () => {
    const onClick = vi.fn<() => void>()
    render(<Button onClick={onClick}>Рассчитать</Button>)
    await userEvent.click(screen.getByRole('button', { name: 'Рассчитать' }))
    expect(onClick).toHaveBeenCalledTimes(1)
  })

  it('не вызывает onClick в disabled', async () => {
    const onClick = vi.fn<() => void>()
    render(
      <Button disabled onClick={onClick}>
        Рассчитать
      </Button>,
    )
    await userEvent.click(screen.getByRole('button', { name: 'Рассчитать' }))
    expect(onClick).not.toHaveBeenCalled()
  })

  it("size='touch' даёт высоту 44", () => {
    render(<Button size="touch">Ок</Button>)
    expect(screen.getByRole('button', { name: 'Ок' })).toHaveClass('h-11')
  })

  it('gives press feedback and a 44px target on phones', () => {
    render(<Button>Ок</Button>)
    expect(screen.getByRole('button', { name: 'Ок' })).toHaveClass(
      'enabled:active:scale-[0.98]',
      'max-md:h-11',
    )
  })

  it('props не перекрывают type и data-variant', () => {
    render(<Button {...{ type: undefined, 'data-variant': 'x' }}>Ок</Button>)
    const button = screen.getByRole('button', { name: 'Ок' })
    expect(button).toHaveAttribute('type', 'button')
    expect(button).toHaveAttribute('data-variant', 'outline')
  })
})
