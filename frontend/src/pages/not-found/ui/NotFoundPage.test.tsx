import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter, Route, Routes } from 'react-router'
import { expect, it } from 'vitest'

import { NotFoundPage } from './NotFoundPage'

it('leads back to the calculator', async () => {
  render(
    <MemoryRouter initialEntries={['/missing']}>
      <Routes>
        <Route path="/" element={<p>Калькулятор</p>} />
        <Route path="*" element={<NotFoundPage />} />
      </Routes>
    </MemoryRouter>,
  )
  await userEvent.click(screen.getByRole('button', { name: 'К калькулятору' }))
  expect(await screen.findByText('Калькулятор')).toBeVisible()
})
