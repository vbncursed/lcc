import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MotionConfig } from 'motion/react'
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest'

import { Dropdown } from './Dropdown'

const OPTIONS = [
  { value: 'msk', label: 'Москва' },
  { value: 'spb', label: 'Санкт-Петербург' },
  { value: 'nsk', label: 'Новосибирск' },
  { value: 'kzn', label: 'Казань' },
] as const

type City = (typeof OPTIONS)[number]['value']

function setup(props: Partial<Parameters<typeof Dropdown<City>>[0]> = {}) {
  const onChange = vi.fn<(value: City) => void>()
  const view = render(
    <MotionConfig reducedMotion="always">
      <Dropdown<City> label="Город" value={null} options={OPTIONS} onChange={onChange} {...props} />
    </MotionConfig>,
  )
  const trigger = screen.getByRole('button', { name: /Город/ })
  return { onChange, trigger, user: userEvent.setup(), ...view }
}

const closed = () => waitFor(() => expect(screen.queryByRole('listbox')).not.toBeInTheDocument())
const activeLabel = () => {
  const id = screen.getByRole('listbox').getAttribute('aria-activedescendant')
  return id ? document.getElementById(id)?.textContent : null
}

describe('Dropdown', () => {
  it('клик по триггеру открывает список, повторный клик закрывает', async () => {
    const { trigger, user } = setup()
    expect(trigger).toHaveAttribute('aria-haspopup', 'listbox')
    expect(trigger).toHaveAttribute('aria-expanded', 'false')
    await user.click(trigger)
    expect(screen.getByRole('listbox', { name: 'Город' })).toBeInTheDocument()
    expect(trigger).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getAllByRole('option')).toHaveLength(4)
    await user.click(trigger)
    await closed()
    expect(trigger).toHaveAttribute('aria-expanded', 'false')
  })

  it('клик по варианту вызывает onChange и закрывает', async () => {
    const { onChange, trigger, user } = setup()
    await user.click(trigger)
    await user.click(screen.getByRole('option', { name: 'Казань' }))
    expect(onChange).toHaveBeenCalledWith('kzn')
    await closed()
    expect(trigger).toHaveFocus()
  })

  it('Escape закрывает и возвращает фокус на триггер', async () => {
    const { trigger, user } = setup()
    await user.click(trigger)
    expect(screen.getByRole('listbox')).toHaveFocus()
    await user.keyboard('{Escape}')
    await closed()
    expect(trigger).toHaveFocus()
  })

  it('ArrowDown/ArrowUp двигают активный вариант, Home/End прыгают', async () => {
    const { trigger, user } = setup({ value: 'spb' })
    await user.click(trigger)
    expect(activeLabel()).toBe('Санкт-Петербург')
    await user.keyboard('{ArrowDown}')
    expect(activeLabel()).toBe('Новосибирск')
    await user.keyboard('{ArrowUp}{ArrowUp}')
    expect(activeLabel()).toBe('Москва')
    await user.keyboard('{ArrowUp}')
    expect(activeLabel()).toBe('Москва')
    await user.keyboard('{End}')
    expect(activeLabel()).toBe('Казань')
    await user.keyboard('{Home}')
    expect(activeLabel()).toBe('Москва')
  })

  it('ArrowDown на закрытом триггере открывает список', async () => {
    const { trigger, user } = setup()
    trigger.focus()
    await user.keyboard('{ArrowDown}')
    expect(screen.getByRole('listbox')).toBeInTheDocument()
  })

  it.each(['{Enter}', ' '])('%j выбирает активный вариант', async (key) => {
    const { onChange, trigger, user } = setup()
    await user.click(trigger)
    await user.keyboard(`{ArrowDown}${key}`)
    expect(onChange).toHaveBeenCalledWith('spb')
    await closed()
  })

  it('буква переводит активность на ближайший вариант с этой буквы', async () => {
    const { onChange, trigger, user } = setup()
    await user.click(trigger)
    await user.keyboard('н')
    expect(activeLabel()).toBe('Новосибирск')
    await user.keyboard('к')
    expect(activeLabel()).toBe('Казань')
    await user.keyboard('{Enter}')
    expect(onChange).toHaveBeenCalledWith('kzn')
  })

  it('одна и та же буква циклически переходит по вариантам с этой буквой', async () => {
    const options = [
      { value: 'msk', label: 'Москва' },
      { value: 'spb', label: 'Мурманск' },
      { value: 'kzn', label: 'Казань' },
    ] as const
    const { onChange, trigger, user } = setup({ options })
    await user.click(trigger)
    await user.keyboard('м')
    expect(activeLabel()).toBe('Мурманск')
    await user.keyboard('м')
    expect(activeLabel()).toBe('Москва')
    await user.keyboard('м{Enter}')
    expect(onChange).toHaveBeenCalledWith('spb')
  })

  it('Enter и пробел выбирают активный вариант, Tab закрывает без выбора', async () => {
    const { onChange, trigger, user } = setup()
    await user.click(trigger)
    await user.keyboard('{Enter}')
    expect(onChange).toHaveBeenLastCalledWith('msk')
    await user.click(trigger)
    await user.keyboard('{ArrowDown} ')
    expect(onChange).toHaveBeenLastCalledWith('spb')
    await user.click(trigger)
    await user.keyboard('{Tab}')
    await closed()
    expect(onChange).toHaveBeenCalledTimes(2)
  })

  it('буква без совпадения и сочетание с Ctrl не меняют активный вариант', async () => {
    const { onChange, trigger, user } = setup()
    await user.click(trigger)
    await user.keyboard('{ArrowDown}')
    const before = activeLabel()
    await user.keyboard('ю')
    expect(activeLabel()).toBe(before)
    await user.keyboard('{Control>}н{/Control}')
    expect(activeLabel()).toBe(before)
    await user.keyboard('{F2}')
    expect(activeLabel()).toBe(before)
    expect(onChange).not.toHaveBeenCalled()
  })

  it('клик снаружи закрывает', async () => {
    const { trigger, user } = setup()
    await user.click(trigger)
    await user.click(document.body)
    await closed()
  })

  it('disabled не открывает', async () => {
    const { trigger, user } = setup({ disabled: true })
    await user.click(trigger)
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument()
  })

  it('пустой options показывает «Нет вариантов» и не ломает клавиатуру', async () => {
    const { onChange, trigger, user } = setup({ options: [] })
    await user.click(trigger)
    expect(screen.getByText('Нет вариантов')).toBeInTheDocument()
    await user.keyboard('{ArrowDown}{End}{Home}ф{Enter}')
    expect(onChange).not.toHaveBeenCalled()
    expect(screen.getByRole('listbox')).not.toHaveAttribute('aria-activedescendant')
    await user.keyboard('{Escape}')
    await closed()
  })

  it('длинное значение обрезается в триггере, title и список содержат полный текст', async () => {
    const long = 'Очень длинное название региона, которое не помещается в одну строку'
    const { trigger, user } = setup({ value: 'msk', options: [{ value: 'msk', label: long }] })
    expect(trigger).toHaveAttribute('title', long)
    expect(trigger.querySelector('.truncate')).toHaveTextContent(long)
    await user.click(trigger)
    expect(screen.getByRole('option', { name: long })).toHaveAttribute('aria-selected', 'true')
  })

  it('смена options при открытом списке не оставляет активным несуществующий вариант', async () => {
    const { user, trigger, rerender, onChange } = setup()
    await user.click(trigger)
    await user.keyboard('{End}')
    expect(activeLabel()).toBe('Казань')
    rerender(
      <MotionConfig reducedMotion="always">
        <Dropdown<City>
          label="Город"
          value={null}
          options={OPTIONS.slice(0, 1)}
          onChange={onChange}
        />
      </MotionConfig>,
    )
    expect(screen.getAllByRole('option')).toHaveLength(1)
    expect(screen.getByRole('listbox')).not.toHaveAttribute('aria-activedescendant')
    await user.keyboard('{ArrowDown}')
    expect(activeLabel()).toBe('Москва')
  })

  it('удалённый активный вариант не становится активным снова при возврате в options', async () => {
    const { user, trigger, rerender, onChange } = setup()
    const view = (options: typeof OPTIONS | ReadonlyArray<(typeof OPTIONS)[number]>) => (
      <MotionConfig reducedMotion="always">
        <Dropdown<City> label="Город" value={null} options={options} onChange={onChange} />
      </MotionConfig>
    )
    await user.click(trigger)
    await user.keyboard('{End}')
    rerender(view(OPTIONS.slice(0, 1)))
    rerender(view(OPTIONS))
    expect(screen.getByRole('listbox')).not.toHaveAttribute('aria-activedescendant')
  })

  it('длинное слово без пробелов переносится, а не обрезается', async () => {
    const long = 'Абвгдежзиклмнопрстуфхцчшщъыьэюяабвгдежзиклмнопрстуфхцчшщъыьэюя'
    const { trigger, user } = setup({ options: [{ value: 'msk', label: long }] })
    await user.click(trigger)
    const span = screen.getByRole('option', { name: long }).querySelector('span')
    expect(span).toHaveTextContent(long)
    expect(span).toHaveClass('min-w-0', 'break-words')
  })

  describe('scrollIntoView', () => {
    let spy: MockInstance<Element['scrollIntoView']>
    beforeEach(() => {
      spy = vi.spyOn(Element.prototype, 'scrollIntoView')
    })
    afterEach(() => {
      spy.mockRestore()
    })

    it('вызывается при клавиатурной навигации, но не при ререндере родителя и наведении', async () => {
      const { user, trigger, rerender, onChange } = setup()
      await user.click(trigger)
      const calls = spy.mock.calls.length
      rerender(
        <MotionConfig reducedMotion="always">
          <Dropdown<City> label="Город" value={null} options={OPTIONS} onChange={onChange} />
        </MotionConfig>,
      )
      expect(spy).toHaveBeenCalledTimes(calls)
      await user.hover(screen.getByRole('option', { name: 'Казань' }))
      expect(activeLabel()).toBe('Казань')
      expect(spy).toHaveBeenCalledTimes(calls)
      await user.keyboard('{ArrowUp}')
      expect(spy).toHaveBeenCalledTimes(calls + 1)
    })
  })

  it('value не из списка выводит плейсхолдер', () => {
    render(
      <Dropdown<string>
        label="Город"
        value="zzz"
        options={OPTIONS}
        onChange={vi.fn<() => void>()}
        placeholder="Выберите город"
      />,
    )
    expect(screen.getByRole('button', { name: /Город/ })).toHaveTextContent('Выберите город')
  })

  it('error выводится под триггером', () => {
    const { trigger } = setup({ error: 'Обязательное поле' })
    expect(trigger).toHaveAccessibleDescription('Обязательное поле')
    expect(trigger).toHaveClass('border-error')
    expect(screen.getByText('Обязательное поле')).toHaveClass('text-error')
  })

  it('links the hint and the error to the trigger and marks it invalid', () => {
    const { trigger } = setup({ hint: 'Подсказка', error: 'Ошибка' })
    expect(trigger).toHaveAccessibleDescription('Подсказка Ошибка')
    expect(trigger).toBeInvalid()
  })

  describe('list anchoring', () => {
    it('anchors the list to the trigger, not to the hint or the error', async () => {
      const { trigger, user } = setup({ hint: 'Подсказка', error: 'Ошибка' })
      await user.click(trigger)
      const anchor = screen.getByRole('listbox').closest('.relative')
      expect(anchor).toContainElement(trigger)
      expect(anchor).not.toContainElement(screen.getByText('Подсказка'))
      expect(anchor).not.toContainElement(screen.getByText('Ошибка'))
    })

    it('anchors the list to the trigger without notes', async () => {
      const { trigger, user } = setup()
      await user.click(trigger)
      const anchor = screen.getByRole('listbox').closest('.relative')
      expect(anchor).toContainElement(trigger)
      expect(anchor).not.toContainElement(screen.getByText('Город'))
    })
  })
})

describe('Dropdown notes', () => {
  it('puts hint then error into one wrapper, the third child of the root', () => {
    setup({ id: 'c', hint: 'Подсказка', error: 'Ошибка' })
    const root = screen.getByText('Город').parentElement!
    expect(root.children).toHaveLength(3)
    expect([...root.children[2]!.children].map((c) => c.id)).toEqual(['c-hint', 'c-error'])
  })

  it('renders no notes wrapper without hint and error', () => {
    setup()
    expect(screen.getByText('Город').parentElement!.children).toHaveLength(2)
  })
})
