import { render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { Vsep } from './Vsep'

describe('Vsep', () => {
  it('скрыт от вспомогательных технологий', () => {
    const { container } = render(<Vsep />)
    expect(container.firstElementChild).toHaveAttribute('aria-hidden', 'true')
  })
})
