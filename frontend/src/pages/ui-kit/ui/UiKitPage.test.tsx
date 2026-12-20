import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'

import { UiKitPage } from '../index'

const NAMES = [
  'Button',
  'TextField',
  'PasswordField',
  'Banner',
  'Card',
  'Vsep',
  'Logo',
  'ThemeButton',
  'Dropdown',
  'DataTable',
  'ComparisonBars',
  'SectionAccordion',
  'Tabs',
]

describe('UiKitPage', () => {
  it('shows the title and every component in both themes', () => {
    render(<UiKitPage />)
    expect(screen.getByRole('heading', { level: 1, name: 'Галерея компонентов' })).toBeVisible()
    for (const theme of ['light', 'dark']) {
      const panel = screen.getByTestId(`panel-${theme}`)
      expect(panel).toHaveAttribute('data-theme', theme)
      for (const name of NAMES) {
        expect(within(panel).getByRole('heading', { level: 3, name })).toBeVisible()
      }
    }
  })

  it('renders working components inside each panel', () => {
    render(<UiKitPage />)
    for (const theme of ['light', 'dark']) {
      const panel = screen.getByTestId(`panel-${theme}`)
      expect(within(panel).getByRole('table')).toBeVisible()
      expect(within(panel).getByRole('tablist')).toBeVisible()
      expect(within(panel).getByRole('alert')).toBeVisible()
      expect(within(panel).getByRole('button', { name: 'Рассчитать' })).toBeVisible()
      const trigger = within(panel).getByRole('button', { name: /Регион строительства/ })
      expect(trigger).toHaveAttribute('aria-haspopup', 'listbox')
    }
  })

  it('offers the real regions in the dropdown', async () => {
    render(<UiKitPage />)
    const panel = screen.getByTestId('panel-light')
    await userEvent.click(within(panel).getByRole('button', { name: /Регион строительства/ }))
    expect(
      within(panel).getByRole('option', { name: 'Томская область 70 Каргасокский р-н' }),
    ).toBeInTheDocument()
    expect(
      within(panel).getByRole('option', { name: 'ХМАО 86 (2 ценовая зона) г. Сургут' }),
    ).toBeInTheDocument()
  })

  it('reveals the demo password on «Сгенерировать»', async () => {
    const user = userEvent.setup()
    render(<UiKitPage />)
    const panel = screen.getByTestId('panel-light')
    const field = within(panel).getByLabelText('Сгенерированный пароль', { exact: true })
    expect(field).toHaveAttribute('type', 'password')
    await user.click(within(panel).getByRole('button', { name: 'Сгенерировать' }))
    await waitFor(() => expect(field).toHaveAttribute('type', 'text'))
    expect(field).toHaveValue('Tn3Wc8-bY5eFg-j6KsLd')
  })

  it('opens the modal demo from the toolbar and closes it with Escape', async () => {
    const user = userEvent.setup()
    render(<UiKitPage />)
    await user.click(screen.getByRole('button', { name: 'Открыть окно' }))
    expect(screen.getByRole('dialog', { name: 'Пример окна' })).toBeInTheDocument()
    await user.keyboard('{Escape}')
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
  })
})
