import './zod-config'

import { describe, expect, it } from 'vitest'
import { z } from 'zod'

describe('zod config', () => {
  it('runs without the eval probe so a strict CSP stays quiet', () => {
    expect(z.core.globalConfig.jitless).toBe(true)
  })
})
