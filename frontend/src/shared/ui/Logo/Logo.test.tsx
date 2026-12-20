import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { Logo } from './Logo'

describe('Logo', () => {
  it('ведёт на сайт компании в новой вкладке', () => {
    render(<Logo />)
    const link = screen.getByRole('link', {
      name: 'ИНТИ: открыть сайт в новой вкладке',
    })
    expect(link).toHaveAttribute('href', 'https://inti.expert/')
    expect(link).toHaveAttribute('target', '_blank')
    expect(link.getAttribute('rel')).toContain('noopener')
    expect(link.getAttribute('rel')).toContain('noreferrer')
  })

  it('картинка декоративна: имя даёт ссылка', () => {
    const { container } = render(<Logo />)
    expect(container.querySelector('svg')).toHaveAttribute('aria-hidden', 'true')
  })
})
