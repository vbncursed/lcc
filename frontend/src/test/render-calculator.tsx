import type { ReactElement } from 'react'

import { QueryClientProvider } from '@tanstack/react-query'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MotionConfig } from 'motion/react'
import { MemoryRouter, Route, Routes } from 'react-router'

import { queryClient } from '@/shared/api'

// Renders the calculator page at "/" next to a stub matrix route and waits for the form.
export async function renderCalculator(page: ReactElement) {
  const user = userEvent.setup()
  render(
    <MotionConfig reducedMotion="always">
      <QueryClientProvider client={queryClient}>
        <MemoryRouter initialEntries={['/']}>
          <Routes>
            <Route path="/" element={page} />
            <Route path="/matrix" element={<h1>Страница матрицы</h1>} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>
    </MotionConfig>,
  )
  await screen.findByRole('button', { name: /Параметры объекта/ })
  return user
}
