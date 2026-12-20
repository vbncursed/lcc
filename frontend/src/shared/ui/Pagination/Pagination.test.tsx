import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'

import { setViewportWidth } from '@/test/viewport'

import { Pagination } from './Pagination'

const setup = (page: number, total: number) => {
  const onChange = vi.fn<(page: number) => void>()
  render(<Pagination page={page} pageSize={10} total={total} onChange={onChange} />)
  return { onChange, user: userEvent.setup() }
}

describe('Pagination', () => {
  it('renders nothing for a single page', () => {
    setup(1, 10)
    expect(screen.queryByRole('navigation')).not.toBeInTheDocument()
  })

  it('shows the range and marks the current page', () => {
    setup(1, 47)
    expect(screen.getByRole('status')).toHaveTextContent('1–10 из 47')
    expect(screen.getByRole('button', { name: 'Страница 1' })).toHaveAttribute(
      'aria-current',
      'page',
    )
    expect(screen.getByRole('button', { name: 'Назад' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Вперёд' })).toBeEnabled()
    expect(screen.queryByRole('form', { name: 'Перейти к странице' })).not.toBeInTheDocument()
  })

  it('disables «Вперёд» on the last page and trims the last range', () => {
    setup(5, 47)
    expect(screen.getByRole('status')).toHaveTextContent('41–47 из 47')
    expect(screen.getByRole('button', { name: 'Вперёд' })).toBeDisabled()
  })

  it('goes to the neighbour and to a numbered page', async () => {
    const { onChange, user } = setup(2, 47)
    await user.click(screen.getByRole('button', { name: 'Вперёд' }))
    await user.click(screen.getByRole('button', { name: 'Назад' }))
    await user.click(screen.getByRole('button', { name: 'Страница 5' }))
    expect(onChange.mock.calls).toEqual([[3], [1], [5]])
  })

  it('elides distant pages with an ellipsis', () => {
    setup(6, 1284)
    const nav = screen.getByRole('navigation', { name: 'Страницы' })
    expect(within(nav).getAllByText('…')).toHaveLength(2)
    expect(within(nav).getByRole('button', { name: 'Страница 129' })).toBeVisible()
    expect(screen.getByRole('status')).toHaveTextContent('51–60 из 1 284')
  })

  it('jumps to a typed page and rejects an out-of-range one', async () => {
    const { onChange, user } = setup(6, 1284)
    const field = screen.getByLabelText('Номер страницы')
    await user.type(field, '130')
    await user.click(screen.getByRole('button', { name: 'Перейти' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Введите номер от 1 до 129')
    expect(onChange).not.toHaveBeenCalled()
    await user.clear(field)
    await user.type(field, '42')
    await user.click(screen.getByRole('button', { name: 'Перейти' }))
    expect(onChange).toHaveBeenCalledWith(42)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('rejects an empty jump', async () => {
    const { onChange, user } = setup(6, 1284)
    await user.click(screen.getByRole('button', { name: 'Перейти' }))
    expect(await screen.findByRole('alert')).toBeVisible()
    expect(onChange).not.toHaveBeenCalled()
  })

  it('collapses to a compact line on a phone', async () => {
    setViewportWidth(390)
    const { onChange, user } = setup(6, 1284)
    expect(screen.getByRole('status')).toHaveTextContent('Страница 6 из 129')
    expect(screen.queryByRole('button', { name: 'Страница 7' })).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Вперёд' }))
    expect(onChange).toHaveBeenCalledWith(7)
    expect(screen.getByRole('form', { name: 'Перейти к странице' })).toBeVisible()
  })

  it('offers the jump field on a phone only when the strip cannot show every page', () => {
    setViewportWidth(390)
    setup(2, 47)
    expect(screen.getByRole('status')).toHaveTextContent('Страница 2 из 5')
    expect(screen.queryByRole('form', { name: 'Перейти к странице' })).not.toBeInTheDocument()
  })

  it('holds the place of the strip while the total is unknown', () => {
    const { container } = render(
      <Pagination page={1} pageSize={10} total={undefined} onChange={() => {}} />,
    )
    expect(container.firstElementChild).toHaveAttribute('aria-hidden', 'true')
    expect(screen.queryByRole('navigation')).not.toBeInTheDocument()
  })
})
