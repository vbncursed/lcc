import { expect, it } from 'vitest'

import { cn } from './cn'

it('joins classes and resolves tailwind conflicts', () => {
  expect(cn('a', false, 'p-2', 'p-4')).toBe('a p-4')
})
