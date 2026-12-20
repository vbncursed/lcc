import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MotionConfig } from 'motion/react'
import { describe, expect, it, vi } from 'vitest'

import { SectionAccordion } from './SectionAccordion'

const setup = (props: Partial<Parameters<typeof SectionAccordion>[0]> = {}) =>
  render(
    <MotionConfig reducedMotion="always">
      <SectionAccordion title="Капекс" count={3} {...props}>
        Содержимое
      </SectionAccordion>
    </MotionConfig>,
  )

describe('SectionAccordion', () => {
  it('по умолчанию закрыт, мышь и клавиша переключают aria-expanded', async () => {
    const user = userEvent.setup()
    setup()
    const head = screen.getByRole('button', { name: /Капекс/ })
    expect(head).toHaveAttribute('aria-expanded', 'false')
    expect(screen.queryByText('Содержимое')).not.toBeInTheDocument()
    await user.click(head)
    expect(head).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByRole('region', { name: /Капекс/ })).toHaveTextContent('Содержимое')
    expect(head).toHaveAttribute('aria-controls', screen.getByRole('region').id)
    head.focus()
    await user.keyboard('{Enter}')
    expect(head).toHaveAttribute('aria-expanded', 'false')
    await waitFor(() => expect(screen.queryByText('Содержимое')).not.toBeInTheDocument())
    await user.keyboard(' ')
    expect(head).toHaveAttribute('aria-expanded', 'true')
  })

  it('defaultOpen открывает сразу, count выводится', () => {
    setup({ defaultOpen: true })
    expect(screen.getByText('Содержимое')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: /Капекс/ })).toHaveTextContent('3')
  })
})

describe('SectionAccordion overflow', () => {
  it('does not clip the body once open, so dropdown lists stay visible', async () => {
    const user = userEvent.setup()
    setup()
    await user.click(screen.getByRole('button', { name: /Капекс/ }))
    await waitFor(() => expect(screen.getByRole('region')).toHaveStyle({ overflow: 'visible' }))
    expect(screen.getByRole('region').closest('div')).not.toHaveClass('overflow-hidden')
  })

  it('is not clipped when open by default', () => {
    setup({ defaultOpen: true })
    expect(screen.getByRole('region')).toHaveStyle({ overflow: 'visible' })
  })
})

describe('SectionAccordion controlled', () => {
  it('follows open and reports toggles', async () => {
    const user = userEvent.setup()
    const calls: boolean[] = []
    setup({ open: false, onOpenChange: (o) => calls.push(o) })
    const head = screen.getByRole('button', { name: /Капекс/ })
    await user.click(head)
    expect(calls).toEqual([true])
    expect(head).toHaveAttribute('aria-expanded', 'false')
  })
})

describe('SectionAccordion scroll into view', () => {
  it('brings the header into view once a click-opened section has settled', async () => {
    const spy = vi.spyOn(Element.prototype, 'scrollIntoView')
    const user = userEvent.setup()
    setup()
    const head = screen.getByRole('button', { name: /Капекс/ })
    await user.click(head)
    await waitFor(() =>
      expect(spy).toHaveBeenCalledWith(expect.objectContaining({ block: 'nearest' })),
    )
    expect(spy.mock.contexts[0]).toBe(head)
    spy.mockRestore()
  })

  it('does not scroll when opened by the parent (the error flow scrolls to the field)', async () => {
    const spy = vi.spyOn(Element.prototype, 'scrollIntoView')
    const view = setup({ open: false })
    view.rerender(
      <MotionConfig reducedMotion="always">
        <SectionAccordion title="Капекс" open>
          Содержимое
        </SectionAccordion>
      </MotionConfig>,
    )
    await screen.findByText('Содержимое')
    expect(spy).not.toHaveBeenCalled()
    spy.mockRestore()
  })
})
