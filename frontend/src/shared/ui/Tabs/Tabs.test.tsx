import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState } from 'react'
import { describe, expect, it } from 'vitest'

import { panelId, tabId } from './ids'
import { Tabs } from './Tabs'

const ITEMS = [
  { id: 'data', label: 'Данные' },
  { id: 'result', label: 'Результат' },
  { id: 'extra', label: 'Ещё' },
]

function Harness() {
  const [value, setValue] = useState('data')
  return <Tabs items={ITEMS} value={value} onChange={setValue} />
}

describe('Tabs', () => {
  it('выбранная вкладка aria-selected и единственная в порядке табуляции', () => {
    render(<Harness />)
    expect(screen.getByRole('tablist')).toBeInTheDocument()
    expect(screen.getByRole('tab', { name: 'Данные' })).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('tab', { name: 'Данные' })).toHaveAttribute('tabindex', '0')
    expect(screen.getByRole('tab', { name: 'Результат' })).toHaveAttribute('tabindex', '-1')
  })

  it('клик выбирает вкладку', async () => {
    render(<Harness />)
    await userEvent.click(screen.getByRole('tab', { name: 'Результат' }))
    expect(screen.getByRole('tab', { name: 'Результат' })).toHaveAttribute('aria-selected', 'true')
  })

  it('стрелки, Home и End меняют значение и переносят фокус', async () => {
    const user = userEvent.setup()
    render(<Harness />)
    screen.getByRole('tab', { name: 'Данные' }).focus()
    await user.keyboard('{ArrowRight}')
    expect(screen.getByRole('tab', { name: 'Результат' })).toHaveFocus()
    expect(screen.getByRole('tab', { name: 'Результат' })).toHaveAttribute('aria-selected', 'true')
    await user.keyboard('{End}')
    expect(screen.getByRole('tab', { name: 'Ещё' })).toHaveFocus()
    await user.keyboard('{ArrowRight}')
    expect(screen.getByRole('tab', { name: 'Данные' })).toHaveFocus()
    await user.keyboard('{ArrowLeft}')
    expect(screen.getByRole('tab', { name: 'Ещё' })).toHaveFocus()
    await user.keyboard('{Home}')
    expect(screen.getByRole('tab', { name: 'Данные' })).toHaveFocus()
    expect(screen.getByRole('tab', { name: 'Данные' })).toHaveAttribute('aria-selected', 'true')
  })

  it('другие клавиши ничего не меняют', async () => {
    const user = userEvent.setup()
    render(<Harness />)
    screen.getByRole('tab', { name: 'Данные' }).focus()
    await user.keyboard('{ArrowDown}a')
    expect(screen.getByRole('tab', { name: 'Данные' })).toHaveFocus()
    expect(screen.getByRole('tab', { name: 'Данные' })).toHaveAttribute('aria-selected', 'true')
  })

  it('id вкладок уникальны для двух Tabs с одинаковыми элементами', () => {
    render(
      <>
        <Harness />
        <Harness />
      </>,
    )
    const ids = screen.getAllByRole('tab').map((t) => t.id)
    expect(ids).toHaveLength(6)
    expect(new Set(ids).size).toBe(6)
  })

  it('с idPrefix вкладки получают предсказуемые id и aria-controls', () => {
    render(<Tabs items={ITEMS} value="data" onChange={() => {}} idPrefix="calc" />)
    const tab = screen.getByRole('tab', { name: 'Результат' })
    expect(tab.id).toBe(tabId('calc', 'result'))
    expect(tab).toHaveAttribute('aria-controls', panelId('calc', 'result'))
  })

  it('без idPrefix aria-controls не задаётся', () => {
    render(<Harness />)
    expect(screen.getByRole('tab', { name: 'Данные' })).not.toHaveAttribute('aria-controls')
  })

  it('вариант pills сохраняет роли и клавиатуру', async () => {
    const user = userEvent.setup()
    render(<Tabs items={ITEMS} value="data" onChange={() => {}} variant="pills" />)
    expect(screen.getAllByRole('tab')).toHaveLength(3)
    screen.getByRole('tab', { name: 'Данные' }).focus()
    await user.keyboard('{ArrowRight}')
    expect(screen.getByRole('tab', { name: 'Результат' })).toHaveFocus()
  })
})
