/** Brings the top of an element into view, without animation for people who ask for less motion. */
export function scrollToStart(el: HTMLElement | null) {
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  el?.scrollIntoView({ block: 'start', behavior: reduced ? 'auto' : 'smooth' })
}
