import '@testing-library/jest-dom/vitest'

import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'

import { matchesQuery, resetViewport, subscribeViewport } from './viewport'

afterEach(() => {
  cleanup()
  resetViewport()
})

window.matchMedia = (query: string): MediaQueryList => {
  const unsubscribe = new Map<EventListenerOrEventListenerObject, () => void>()
  return {
    get matches() {
      return matchesQuery(query)
    },
    media: query,
    onchange: null,
    addEventListener: (_type: string, listener: EventListenerOrEventListenerObject) => {
      const call = () =>
        typeof listener === 'function'
          ? listener(new Event('change'))
          : listener.handleEvent(new Event('change'))
      unsubscribe.set(listener, subscribeViewport(call))
    },
    removeEventListener: (_type: string, listener: EventListenerOrEventListenerObject) => {
      unsubscribe.get(listener)?.()
      unsubscribe.delete(listener)
    },
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  } as MediaQueryList
}

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
}

Element.prototype.scrollIntoView = () => {}
