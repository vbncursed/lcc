import { describe, expect, it, vi } from 'vitest'

import { generatePassword } from './generate-password'

const SAMPLES = 2000
const samples = () => Array.from({ length: SAMPLES }, () => generatePassword())

describe('generatePassword', () => {
  it('has three groups of six characters with hyphens at indexes 6 and 13', () => {
    for (const p of samples()) {
      expect(p).toMatch(/^[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}-[a-zA-Z2-9]{6}$/)
      expect(p[6]).toBe('-')
      expect(p[13]).toBe('-')
      expect(p).toHaveLength(20)
    }
  })
  it('has exactly one uppercase letter and exactly one digit', () => {
    for (const p of samples()) {
      expect(p.match(/[A-Z]/g)).toHaveLength(1)
      expect(p.match(/\d/g)).toHaveLength(1)
    }
  })
  it('has no ambiguous characters', () => {
    expect(samples().join('')).not.toMatch(/[01ilIoOL]/)
  })
  it('uses getRandomValues and never Math.random', () => {
    const random = vi.spyOn(Math, 'random').mockImplementation(() => {
      throw new Error('Math.random must not be used')
    })
    const crypt = vi.spyOn(crypto, 'getRandomValues')
    try {
      generatePassword()
      expect(crypt).toHaveBeenCalled()
      expect(random).not.toHaveBeenCalled()
    } finally {
      random.mockRestore()
      crypt.mockRestore()
    }
  })
  it('discards raw bytes above the unbiased threshold', () => {
    const spy = vi.spyOn(crypto, 'getRandomValues').mockImplementation((a) => {
      if (a instanceof Uint8Array) {
        a.fill(spy.mock.calls.length === 1 ? 255 : 0)
      }
      return a
    })
    try {
      expect(generatePassword()).toBe('A2aaaa-aaaaaa-aaaaaa')
      expect(spy.mock.calls.length).toBeGreaterThan(1)
    } finally {
      spy.mockRestore()
    }
  })
  it('differs between calls', () => {
    expect(generatePassword()).not.toBe(generatePassword())
  })
  it('varies the positions of the uppercase letter and the digit', () => {
    const upper = new Set<number>()
    const digit = new Set<number>()
    for (const p of samples()) {
      upper.add(p.search(/[A-Z]/))
      digit.add(p.search(/\d/))
    }
    expect(upper.size).toBe(18)
    expect(digit.size).toBe(18)
  })
  it('passes the form minimum length of 8', () => {
    expect(generatePassword().length).toBeGreaterThanOrEqual(8)
  })
})
