import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MotionConfig } from 'motion/react'
import { createRef, StrictMode } from 'react'
import { describe, expect, it } from 'vitest'

import { PasswordField, type PasswordFieldHandle } from './PasswordField'

const setup = (props: Partial<React.ComponentProps<typeof PasswordField>> = {}) => {
  render(
    <MotionConfig reducedMotion="always">
      <PasswordField label="Пароль" autoComplete="current-password" {...props} />
    </MotionConfig>,
  )
  return { user: userEvent.setup(), input: screen.getByLabelText('Пароль', { exact: true }) }
}

describe('PasswordField', () => {
  it('masks the value by default with an accessible show toggle', () => {
    const { input } = setup()
    expect(input).toHaveAttribute('type', 'password')
    const toggle = screen.getByRole('button', { name: 'Показать пароль' })
    expect(toggle).toHaveAttribute('type', 'button')
    expect(toggle).toHaveAttribute('aria-pressed', 'false')
    expect(toggle).toHaveAttribute('aria-controls', input.id)
  })

  it('toggles type, aria-pressed and label, keeps focus and value', async () => {
    const { user, input } = setup()
    await user.type(input, 'secret-123')
    const toggle = screen.getByRole('button', { name: 'Показать пароль' })
    await user.click(toggle)
    expect(input).toHaveAttribute('type', 'text')
    expect(input).toHaveValue('secret-123')
    expect(toggle).toHaveFocus()
    expect(toggle).toHaveAccessibleName('Скрыть пароль')
    expect(toggle).toHaveAttribute('aria-pressed', 'true')
    await user.click(toggle)
    expect(input).toHaveAttribute('type', 'password')
    expect(input).toHaveValue('secret-123')
  })

  it('can start revealed', () => {
    const { input } = setup({ defaultRevealed: true })
    expect(input).toHaveAttribute('type', 'text')
    expect(screen.getByRole('button', { name: 'Скрыть пароль' })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
  })

  it('merges hint, error and describedBy into aria-describedby', () => {
    render(
      <>
        <p id="extra">Дополнительно</p>
        <PasswordField
          label="Пароль"
          autoComplete="new-password"
          hint="Подсказка"
          error="Ошибка"
          describedBy="extra"
        />
      </>,
    )
    const input = screen.getByLabelText('Пароль', { exact: true })
    expect(input).toHaveAccessibleDescription('Подсказка Ошибка Дополнительно')
    expect(input).toHaveAttribute('aria-invalid', 'true')
    expect(input).toHaveAttribute('autocomplete', 'new-password')
  })

  it('hides the password again after a remount', async () => {
    const { user } = setup()
    await user.click(screen.getByRole('button', { name: 'Показать пароль' }))
    document.body.innerHTML = ''
    const again = setup()
    expect(again.input).toHaveAttribute('type', 'password')
  })

  it('reveals and hides through the imperative handle', () => {
    const ref = createRef<PasswordFieldHandle>()
    const { input } = setup({ controlRef: ref })
    act(() => ref.current?.reveal())
    expect(input).toHaveAttribute('type', 'text')
    expect(screen.getByRole('button', { name: 'Скрыть пароль' })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
    act(() => ref.current?.reveal())
    expect(input).toHaveAttribute('type', 'text')
    act(() => ref.current?.hide())
    expect(input).toHaveAttribute('type', 'password')
    act(() => ref.current?.hide())
    expect(input).toHaveAttribute('type', 'password')
  })
})

const setupMoving = (props: Partial<React.ComponentProps<typeof PasswordField>> = {}) => {
  render(
    <MotionConfig reducedMotion="never">
      <PasswordField label="Пароль" autoComplete="current-password" {...props} />
    </MotionConfig>,
  )
  const input = screen.getByLabelText('Пароль', { exact: true })
  const lid = input.parentElement?.querySelector('div[aria-hidden="true"]')
  if (!(input instanceof HTMLInputElement) || !(lid instanceof HTMLElement)) {
    throw new Error('field or lid is missing')
  }
  return { input, lid }
}

const lidSeen = (lid: HTMLElement) => {
  const seen = new Set<string>()
  const watcher = new MutationObserver(() => seen.add(lid.style.transform))
  watcher.observe(lid, { attributes: true, attributeFilter: ['style'] })
  return seen
}

describe('PasswordField eyelid blink', () => {
  it('keeps the old type until the lid is closed, then swaps it', async () => {
    const { input } = setupMoving()
    fireEvent.click(screen.getByRole('button', { name: 'Показать пароль' }))
    expect(input).toHaveAttribute('type', 'password')
    await waitFor(() => expect(input).toHaveAttribute('type', 'text'))
  })

  it('has a decorative lid that blinks once on reveal and again on hide', async () => {
    const { input, lid } = setupMoving()
    expect(lid).toHaveClass('pointer-events-none')
    const seen = lidSeen(lid)
    fireEvent.click(screen.getByRole('button', { name: 'Показать пароль' }))
    await waitFor(() => expect(input).toHaveAttribute('type', 'text'))
    await waitFor(() => expect(seen.size).toBeGreaterThan(1))
    seen.clear()
    fireEvent.click(screen.getByRole('button', { name: 'Скрыть пароль' }))
    await waitFor(() => expect(input).toHaveAttribute('type', 'password'))
    expect(seen.size).toBeGreaterThan(0)
  })

  it('replays only the lid when revealed again through the handle', async () => {
    const ref = createRef<PasswordFieldHandle>()
    const { input, lid } = setupMoving({ controlRef: ref, defaultRevealed: true })
    const seen = lidSeen(lid)
    act(() => ref.current?.reveal())
    expect(input).toHaveAttribute('type', 'text')
    await waitFor(() => expect(seen.size).toBeGreaterThan(0))
    expect(screen.getByRole('button', { name: 'Скрыть пароль' })).toHaveAttribute(
      'aria-pressed',
      'true',
    )
  })

  it('does not blink on mount', async () => {
    const { lid } = setupMoving({ defaultRevealed: true })
    const seen = lidSeen(lid)
    await new Promise((resolve) => setTimeout(resolve, 150))
    expect(seen.size).toBe(0)
  })

  it('ends in the last requested state after a rapid double toggle', async () => {
    const { input } = setupMoving()
    const toggle = screen.getByRole('button', { name: 'Показать пароль' })
    fireEvent.click(toggle)
    fireEvent.click(toggle)
    expect(toggle).toHaveAttribute('aria-pressed', 'false')
    await new Promise((resolve) => setTimeout(resolve, 300))
    expect(input).toHaveAttribute('type', 'password')
    fireEvent.click(toggle)
    fireEvent.click(toggle)
    fireEvent.click(toggle)
    await waitFor(() => expect(input).toHaveAttribute('type', 'text'))
  })

  it('keeps the caret and selection across the swap', async () => {
    const ref = createRef<PasswordFieldHandle>()
    const { input } = setupMoving({ controlRef: ref, defaultValue: 'abcdefgh' })
    input.focus()
    input.setSelectionRange(2, 5)
    act(() => ref.current?.reveal())
    await waitFor(() => expect(input).toHaveAttribute('type', 'text'))
    expect(input.selectionStart).toBe(2)
    expect(input.selectionEnd).toBe(5)
  })

  it('has no lid and swaps instantly with reduced motion', async () => {
    const { user, input } = setup()
    expect(input.parentElement?.querySelector('div[aria-hidden="true"]')).toBeNull()
    await user.click(screen.getByRole('button', { name: 'Показать пароль' }))
    expect(input).toHaveAttribute('type', 'text')
  })
})

describe('PasswordField under StrictMode', () => {
  it('reveals through the handle on a freshly mounted field', () => {
    const ref = createRef<PasswordFieldHandle>()
    render(
      <StrictMode>
        <MotionConfig reducedMotion="always">
          <PasswordField label="Пароль" autoComplete="new-password" controlRef={ref} />
        </MotionConfig>
      </StrictMode>,
    )
    act(() => ref.current?.reveal())
    expect(screen.getByLabelText('Пароль', { exact: true })).toHaveAttribute('type', 'text')
  })
})
