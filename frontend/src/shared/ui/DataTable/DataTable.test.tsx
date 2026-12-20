import { render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { DataTable } from './DataTable'

type Row = { id: string; name: string; price: number }

const ROWS: Row[] = [
  { id: 'a', name: 'Альфа', price: 100 },
  { id: 'b', name: 'Бета', price: 200 },
]

const COLUMNS = [
  { key: 'name', header: 'Название' },
  { key: 'price', header: 'Цена', align: 'end' },
] as const

const setup = (props: Partial<Parameters<typeof DataTable<Row>>[0]> = {}) =>
  render(
    <DataTable<Row>
      caption="Список позиций"
      columns={COLUMNS}
      rows={ROWS}
      rowKey={(r) => r.id}
      {...props}
    />,
  )

describe('DataTable', () => {
  it('выводит заголовки, ячейки и подпись', () => {
    setup()
    expect(screen.getByRole('table', { name: 'Список позиций' })).toBeInTheDocument()
    expect(screen.getByRole('columnheader', { name: 'Цена' })).toBeInTheDocument()
    expect(screen.getByRole('cell', { name: 'Бета' })).toBeInTheDocument()
    expect(screen.getByRole('cell', { name: '200' })).toBeInTheDocument()
  })

  it('у заголовка есть нижний разделитель', () => {
    setup()
    expect(screen.getByRole('columnheader', { name: 'Цена' })).toHaveClass('border-b')
  })

  it('render ячейки заменяет значение', () => {
    setup({
      columns: [{ key: 'name', header: 'Название', render: (r) => <a href="#x">{r.name}!</a> }],
    })
    expect(screen.getByRole('link', { name: 'Альфа!' })).toBeInTheDocument()
  })

  it('объявляет выбранную строку текстом для скринридеров', () => {
    setup({ selectedKey: 'b' })
    const rows = screen.getAllByRole('row')
    expect(rows[1]).not.toHaveTextContent('Выделенная строка')
    expect(rows[2]).toHaveTextContent('Выделенная строка: Бета')
  })

  it('числовые столбцы выровнены вправо', () => {
    setup()
    expect(screen.getByRole('columnheader', { name: 'Цена' })).toHaveClass('text-right')
    expect(screen.getByRole('cell', { name: '100' })).toHaveClass('text-right')
    expect(screen.getByRole('cell', { name: 'Альфа' })).toHaveClass('text-left')
  })

  it('чётные строки с зеброй, последняя без нижнего разделителя', () => {
    setup()
    const first = screen.getByRole('row', { name: /Альфа/ })
    const second = screen.getByRole('row', { name: /Бета/ })
    expect(first).toHaveClass('bg-card')
    expect(second).toHaveClass('bg-zebra')
    expect(within(first).getAllByRole('cell')[0]).toHaveClass('border-b')
    expect(within(second).getAllByRole('cell')[0]).not.toHaveClass('border-b')
  })

  it('пустой rows показывает «Нет данных» на всю ширину', () => {
    setup({ rows: [] })
    expect(screen.getByRole('cell', { name: 'Нет данных' })).toHaveAttribute('colspan', '2')
  })
})

describe('DataTable emptyText', () => {
  it('replaces the default empty message', () => {
    render(
      <DataTable
        caption="Пусто"
        columns={[{ key: 'a', header: 'A' }]}
        rows={[]}
        rowKey={(r: { a: string }) => r.a}
        emptyText="Нет пользователей"
      />,
    )
    expect(screen.getByText('Нет пользователей')).toBeVisible()
  })
})
