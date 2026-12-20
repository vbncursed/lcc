import { render, screen, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import type { BlockDto } from '@/shared/api'

import { MatrixTable } from './MatrixTable'

const table = (
  header_rows: number,
  rows: Extract<BlockDto, { kind: 'table' }>['rows'],
): BlockDto => ({
  kind: 'table',
  header_rows,
  rows,
})

const pinned = (el: HTMLElement) => el.className.includes('sticky')

const SAMPLE = table(2, [
  [
    { text: 'Конструкция', rowspan: 2 },
    { text: 'Регионы', colspan: 2 },
  ],
  [{ text: 'ХМАО' }, { text: 'ЯНАО' }],
  [
    { text: 'ЖПАТ', rowspan: 2 },
    { text: 'Рекомендуется', tone: 'good' },
    { text: 'Не рекомендуется\n(риск повреждения)', tone: 'bad' },
  ],
  [{ text: 'Возможен', tone: 'conditional' }, { text: 'Без метки' }],
])

describe('MatrixTable', () => {
  it('renders_colspan_rowspan', () => {
    render(<MatrixTable blocks={[SAMPLE]} />)
    expect(screen.getByRole('columnheader', { name: 'Конструкция' })).toHaveAttribute(
      'rowspan',
      '2',
    )
    expect(screen.getByRole('columnheader', { name: 'Регионы' })).toHaveAttribute('colspan', '2')
    expect(screen.getByRole('rowheader', { name: 'ЖПАТ' })).toHaveAttribute('rowspan', '2')
    expect(screen.getByRole('rowheader', { name: 'ЖПАТ' })).toHaveAttribute('scope', 'rowgroup')
    expect(screen.getByRole('columnheader', { name: 'ХМАО' })).not.toHaveAttribute('colspan')
  })

  it('marks_tone_beyond_color', () => {
    render(<MatrixTable blocks={[SAMPLE]} />)
    const bad = screen.getByRole('cell', { name: /Не рекомендуется/ })
    expect(bad).toHaveAttribute('data-tone', 'bad')
    expect(bad.querySelector('svg[aria-hidden="true"]')).not.toBeNull()
    expect(within(bad).getByText('(риск повреждения)')).toBeVisible()
    expect(screen.getByRole('cell', { name: 'Без метки' })).not.toHaveAttribute('data-tone')
    expect(screen.getByRole('cell', { name: 'Без метки' }).querySelector('svg')).toBeNull()
  })

  it('splits_header_rows', () => {
    render(<MatrixTable blocks={[SAMPLE]} />)
    const [head, body] = screen.getAllByRole('rowgroup')
    expect(within(head!).getAllByRole('row')).toHaveLength(2)
    expect(within(body!).getAllByRole('row')).toHaveLength(2)
  })

  it('treats_null_optional_fields_like_missing', () => {
    render(
      <MatrixTable
        blocks={[
          table(1, [
            [{ text: 'Шапка', colspan: null, rowspan: null }],
            [{ text: 'Строка' }, { text: 'Ячейка', colspan: null, rowspan: null, tone: null }],
          ]),
        ]}
      />,
    )
    expect(screen.getByRole('columnheader', { name: 'Шапка' })).not.toHaveAttribute('colspan')
    const cell = screen.getByRole('cell', { name: 'Ячейка' })
    expect(cell).not.toHaveAttribute('rowspan')
    expect(cell).not.toHaveAttribute('data-tone')
  })

  it('renders headings and notes', () => {
    render(
      <MatrixTable
        blocks={[
          { kind: 'heading', text: 'Раздел' },
          { kind: 'note', text: '* Сноска' },
        ]}
      />,
    )
    expect(screen.getByRole('heading', { level: 3, name: 'Раздел' })).toBeVisible()
    expect(screen.getByText('* Сноска').tagName).toBe('P')
  })

  describe('pinned first column', () => {
    it('pins only the group cell in regions, not the second header column', () => {
      render(<MatrixTable blocks={[SAMPLE]} />)
      expect(pinned(screen.getByRole('rowheader', { name: 'ЖПАТ' }))).toBe(true)
      const second = table(0, [
        [{ text: 'Группа', rowspan: 2 }, { text: 'Способ А' }, { text: 'Да', tone: 'good' }],
        [{ text: 'Способ Б' }, { text: 'Нет', tone: 'bad' }],
      ])
      render(<MatrixTable blocks={[second]} />)
      expect(pinned(screen.getByRole('rowheader', { name: 'Группа' }))).toBe(true)
      expect(pinned(screen.getByRole('rowheader', { name: 'Способ А' }))).toBe(false)
      expect(pinned(screen.getByRole('rowheader', { name: 'Способ Б' }))).toBe(false)
    })

    it('pins the first cell of every row when there are no rowspans', () => {
      render(
        <MatrixTable
          blocks={[
            table(1, [
              [{ text: 'Категория' }, { text: 'Описание' }],
              [{ text: 'Первая' }, { text: 'Текст 1' }],
              [{ text: 'Вторая' }, { text: 'Текст 2' }],
            ]),
          ]}
        />,
      )
      expect(pinned(screen.getByRole('rowheader', { name: 'Первая' }))).toBe(true)
      expect(pinned(screen.getByRole('rowheader', { name: 'Вторая' }))).toBe(true)
      expect(pinned(screen.getByRole('cell', { name: 'Текст 1' }))).toBe(false)
    })
  })

  describe('row header heuristic (known limits)', () => {
    it('a row without any tone has only the first cell as header', () => {
      render(<MatrixTable blocks={[table(0, [[{ text: 'A' }, { text: 'B' }, { text: 'C' }]])]} />)
      expect(screen.getAllByRole('rowheader')).toHaveLength(1)
      expect(screen.getAllByRole('cell')).toHaveLength(2)
    })

    it('an untoned cell before the first toned one becomes a header (documents the limit)', () => {
      render(
        <MatrixTable
          blocks={[
            table(0, [[{ text: 'Имя' }, { text: 'Пояснение' }, { text: 'Да', tone: 'good' }]]),
          ]}
        />,
      )
      expect(screen.getAllByRole('rowheader').map((h) => h.textContent)).toEqual([
        'Имя',
        'Пояснение',
      ])
    })

    it('does not fail on an empty row', () => {
      render(<MatrixTable blocks={[table(0, [[], [{ text: 'X' }]])]} />)
      expect(screen.getByRole('rowheader', { name: 'X' })).toBeVisible()
    })
  })

  it('uses colgroup scope for a header spanning columns', () => {
    render(<MatrixTable blocks={[SAMPLE]} />)
    expect(screen.getByRole('columnheader', { name: 'Регионы' })).toHaveAttribute(
      'scope',
      'colgroup',
    )
    expect(screen.getByRole('columnheader', { name: 'ХМАО' })).toHaveAttribute('scope', 'col')
  })

  it('pins the header cell that sits in column 0', () => {
    render(<MatrixTable blocks={[SAMPLE]} />)
    expect(pinned(screen.getByRole('columnheader', { name: 'Конструкция' }))).toBe(true)
    expect(pinned(screen.getByRole('columnheader', { name: 'Регионы' }))).toBe(false)
    expect(pinned(screen.getByRole('columnheader', { name: 'ХМАО' }))).toBe(false)
  })

  it('wraps the table into a focusable named scroll region', () => {
    render(
      <MatrixTable
        blocks={[{ ...SAMPLE, kind: 'table', header_rows: 2, rows: [], caption: 'Подпись' }]}
      />,
    )
    expect(screen.getByRole('region', { name: 'Подпись' })).toHaveAttribute('tabindex', '0')
  })

  it('names the scroll region even without a caption', () => {
    render(<MatrixTable blocks={[SAMPLE]} />)
    expect(screen.getByRole('region', { name: 'Таблица матрицы' })).toHaveAttribute('tabindex', '0')
  })

  it('treats an unknown tone like no tone', () => {
    render(
      <MatrixTable
        blocks={[table(0, [[{ text: 'Имя' }, { text: 'Будущее', tone: JSON.parse('"future"') }]])]}
      />,
    )
    const cell = screen.getByRole('cell', { name: 'Будущее' })
    expect(cell).not.toHaveAttribute('data-tone')
    expect(cell.querySelector('svg')).toBeNull()
  })

  it('keeps the row header as one semibold text on a text-only sheet', () => {
    render(
      <MatrixTable
        blocks={[table(0, [[{ text: 'Первая\nВторая\nТретья' }, { text: 'Описание' }]])]}
      />,
    )
    const header = screen.getByRole('rowheader')
    expect(header.className).toContain('whitespace-pre-line')
    expect(header.className).toContain('font-semibold')
    expect(header.querySelectorAll('span')).toHaveLength(0)
  })
})
