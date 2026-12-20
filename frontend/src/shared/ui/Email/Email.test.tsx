import { render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { Email } from './Email'

describe('Email', () => {
  it('keeps the whole address as text and offers breaks after @ and dots', () => {
    const { container } = render(<Email value="anna.petrova@mail.gpn.ru" />)
    expect(container).toHaveTextContent('anna.petrova@mail.gpn.ru')
    expect(container.querySelectorAll('wbr')).toHaveLength(4)
    expect(container.firstElementChild).toHaveClass('wrap-break-word')
  })
})
