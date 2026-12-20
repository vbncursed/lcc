import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MotionConfig } from 'motion/react'
import { useRef, useState } from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { Modal } from './Modal'

let root: HTMLDivElement

beforeEach(() => {
  root = document.createElement('div')
  root.id = 'root'
  document.body.append(root)
})
afterEach(() => root.remove())

type Props = Partial<Parameters<typeof Modal>[0]>

const noop = () => {}

function Harness({ onClose = noop, children, ...rest }: Props) {
  return (
    <MotionConfig reducedMotion="always">
      <Modal
        open
        onClose={onClose}
        title="Заголовок"
        footer={<button type="button">Готово</button>}
        {...rest}
      >
        {children ?? <input aria-label="Поле" />}
      </Modal>
    </MotionConfig>
  )
}

function WithRef() {
  const ref = useRef<HTMLInputElement>(null)
  return (
    <Harness initialFocusRef={ref}>
      <input aria-label="Первое" />
      <input aria-label="Второе" ref={ref} />
    </Harness>
  )
}

function Opener() {
  const [open, setOpen] = useState(false)
  return (
    <MotionConfig reducedMotion="always">
      <button type="button" onClick={() => setOpen(true)}>
        Открыть
      </button>
      <Modal open={open} onClose={() => setOpen(false)} title="Окно">
        <input aria-label="Поле" />
      </Modal>
    </MotionConfig>
  )
}

const mount = (ui: React.ReactElement) => render(ui, { container: root })

describe('Modal', () => {
  it('portals into document.body with dialog semantics', () => {
    mount(<Harness />)
    const dialog = screen.getByRole('dialog', { name: 'Заголовок' })
    expect(root).not.toContainElement(dialog)
    expect(document.body).toContainElement(dialog)
    expect(dialog).toHaveAttribute('aria-modal', 'true')
    expect(screen.getByRole('heading', { level: 2, name: 'Заголовок' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Закрыть' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Готово' })).toBeInTheDocument()
  })

  it('renders nothing when closed', () => {
    mount(<Harness open={false} />)
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(root).not.toHaveAttribute('inert')
    expect(document.body.style.overflow).toBe('')
  })

  it('focuses initialFocusRef first', () => {
    mount(<WithRef />)
    expect(screen.getByLabelText('Второе')).toHaveFocus()
  })

  it('focuses the first focusable of the body otherwise', () => {
    mount(<Harness />)
    expect(screen.getByLabelText('Поле')).toHaveFocus()
  })

  it('focuses the close button when the body has nothing focusable', () => {
    mount(<Harness>текст</Harness>)
    expect(screen.getByRole('button', { name: 'Закрыть' })).toHaveFocus()
  })

  it('traps Tab and Shift+Tab inside the dialog', async () => {
    const user = userEvent.setup()
    mount(<Harness />)
    const field = screen.getByLabelText('Поле')
    const done = screen.getByRole('button', { name: 'Готово' })
    const close = screen.getByRole('button', { name: 'Закрыть' })
    expect(field).toHaveFocus()
    await user.tab()
    expect(done).toHaveFocus()
    await user.tab()
    expect(close).toHaveFocus()
    await user.tab()
    expect(field).toHaveFocus()
    await user.tab({ shift: true })
    expect(close).toHaveFocus()
    await user.tab({ shift: true })
    expect(done).toHaveFocus()
  })

  it('pulls Tab and Shift+Tab back into the dialog when focus is outside, ignores other keys', async () => {
    const user = userEvent.setup()
    mount(<Harness />)
    const outside = document.createElement('button')
    document.body.append(outside)
    outside.focus()
    await user.tab()
    expect(screen.getByRole('button', { name: 'Закрыть' })).toHaveFocus()
    outside.focus()
    await user.tab({ shift: true })
    expect(screen.getByRole('button', { name: 'Готово' })).toHaveFocus()
    await user.keyboard('a')
    expect(screen.getByRole('button', { name: 'Готово' })).toHaveFocus()
    outside.remove()
  })

  it('opens and closes without #root on the page', () => {
    root.remove()
    const view = render(<Harness />)
    expect(document.body.style.overflow).toBe('hidden')
    view.unmount()
    expect(document.body.style.overflow).toBe('')
    document.body.append(root)
  })

  it('closes once on Escape', async () => {
    const onClose = vi.fn<() => void>()
    const user = userEvent.setup()
    mount(<Harness onClose={onClose} />)
    await user.keyboard('{Escape}')
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('closes on the close button', async () => {
    const onClose = vi.fn<() => void>()
    const user = userEvent.setup()
    mount(<Harness onClose={onClose} />)
    await user.click(screen.getByRole('button', { name: 'Закрыть' }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('closes on a backdrop click but not on a click inside', async () => {
    const onClose = vi.fn<() => void>()
    const user = userEvent.setup()
    mount(<Harness onClose={onClose} />)
    await user.click(screen.getByRole('dialog'))
    await user.click(screen.getByLabelText('Поле'))
    expect(onClose).not.toHaveBeenCalled()
    await user.click(screen.getByTestId('modal-backdrop'))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('makes #root inert and locks the body scroll, then restores both', () => {
    const view = mount(<Harness />)
    expect(root).toHaveAttribute('inert')
    expect(document.body.style.overflow).toBe('hidden')
    view.rerender(<Harness open={false} />)
    expect(root).not.toHaveAttribute('inert')
    expect(document.body.style.overflow).toBe('')
  })

  it('restores the page state on unmount', () => {
    document.body.style.overflow = 'scroll'
    const view = mount(<Harness />)
    view.unmount()
    expect(root).not.toHaveAttribute('inert')
    expect(document.body.style.overflow).toBe('scroll')
    document.body.style.overflow = ''
  })

  it('returns focus to the opener on close', async () => {
    const user = userEvent.setup()
    mount(<Opener />)
    const opener = screen.getByRole('button', { name: 'Открыть' })
    await user.click(opener)
    expect(screen.getByLabelText('Поле')).toHaveFocus()
    await user.keyboard('{Escape}')
    expect(opener).toHaveFocus()
  })

  it('does not throw when the opener is gone', () => {
    const opener = document.createElement('button')
    root.append(opener)
    opener.focus()
    const view = mount(<Harness />)
    opener.remove()
    expect(() => view.rerender(<Harness open={false} />)).not.toThrow()
  })
})

const overflows = () => [document.documentElement, document.body].map((el) => el.style.overflow)

describe('Modal scroll lock', () => {
  it('locks html and body while open and restores their previous values on close', async () => {
    document.documentElement.style.overflow = 'scroll'
    const user = userEvent.setup()
    mount(<Opener />)
    expect(overflows()).toEqual(['scroll', ''])
    await user.click(screen.getByRole('button', { name: 'Открыть' }))
    expect(overflows()).toEqual(['hidden', 'hidden'])
    await user.keyboard('{Escape}')
    await waitFor(() => expect(overflows()).toEqual(['scroll', '']))
    document.documentElement.style.overflow = ''
  })
})
