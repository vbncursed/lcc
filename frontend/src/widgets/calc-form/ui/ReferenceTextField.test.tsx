import { act, fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { ReferenceTextField } from './ReferenceTextField'

function overflow(input: HTMLElement, isOverflowing: boolean) {
  Object.defineProperty(input, 'clientWidth', { configurable: true, value: 100 })
  Object.defineProperty(input, 'scrollWidth', {
    configurable: true,
    value: isOverflowing ? 300 : 100,
  })
}

describe('ReferenceTextField', () => {
  it('сохраняет подсказку сфокусированного поля при уходе указателя', () => {
    render(<ReferenceTextField id="field" label="Марки" value="Длинный текст" />)
    const input = screen.getByLabelText('Марки')
    overflow(input, true)
    act(() => input.focus())
    fireEvent.mouseLeave(input)
    expect(screen.getByRole('tooltip')).toBeInTheDocument()
    fireEvent.blur(input)
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument()
  })

  it('не закрывает подсказку при переходе через зазор и закрывает после ухода с неё', () => {
    render(<ReferenceTextField id="field" label="Марки" value="Длинный текст" />)
    const input = screen.getByLabelText('Марки')
    overflow(input, true)
    fireEvent.mouseEnter(input)
    const tooltip = screen.getByRole('tooltip')
    const bridge = tooltip.parentElement
    expect(bridge).not.toBeNull()
    expect(bridge).toHaveStyle({ paddingTop: '8px' })
    fireEvent.mouseLeave(input, { relatedTarget: bridge })
    expect(screen.getByRole('tooltip')).toBeInTheDocument()
    fireEvent.mouseLeave(bridge!)
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument()
  })

  it('оставляет зазор проходимым, когда подсказка расположена над полем', () => {
    render(<ReferenceTextField id="field" label="Марки" value="Длинный текст" />)
    const input = screen.getByLabelText('Марки')
    overflow(input, true)
    input.getBoundingClientRect = () => DOMRect.fromRect({ x: 20, y: 700, width: 200, height: 44 })
    fireEvent.mouseEnter(input)
    const bridge = screen.getByRole('tooltip').parentElement
    expect(bridge).toHaveStyle({ paddingBottom: '8px' })
    fireEvent.mouseLeave(input, { relatedTarget: bridge })
    expect(screen.getByRole('tooltip')).toBeInTheDocument()
  })

  it('показывает актуальное полное значение при фокусе и закрывает по Escape', () => {
    const { rerender } = render(
      <ReferenceTextField id="field" label="Марки" value="Первое значение" />,
    )
    const input = screen.getByLabelText('Марки')
    overflow(input, true)
    fireEvent.focus(input)
    expect(screen.getByRole('tooltip')).toHaveTextContent('Первое значение')
    rerender(<ReferenceTextField id="field" label="Марки" value="Новое значение" />)
    expect(screen.getByRole('tooltip')).toHaveTextContent('Новое значение')
    fireEvent.keyDown(input, { key: 'Escape' })
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument()
  })

  it('показывает переполнение при наведении и нажатии, но не короткое или пустое значение', () => {
    const { rerender } = render(
      <ReferenceTextField id="field" label="Марки" value="Длинный текст" />,
    )
    const input = screen.getByLabelText('Марки')
    overflow(input, true)
    fireEvent.mouseEnter(input)
    expect(screen.getByRole('tooltip')).toHaveTextContent('Длинный текст')
    fireEvent.mouseLeave(input)
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument()
    fireEvent.click(input)
    expect(screen.getByRole('tooltip')).toBeInTheDocument()
    fireEvent.blur(input)
    overflow(input, false)
    fireEvent.focus(input)
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument()
    rerender(<ReferenceTextField id="field" label="Марки" value="" />)
    overflow(input, true)
    fireEvent.click(input)
    expect(screen.queryByRole('tooltip')).not.toBeInTheDocument()
  })
})
