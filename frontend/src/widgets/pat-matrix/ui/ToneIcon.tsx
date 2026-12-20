import type { ToneDto } from '@/shared/api'

import { cn } from '@/shared/lib'

import { TONE_FG, TONE_ICON_PATH } from '../lib/tone'

export function ToneIcon({ tone }: { tone: ToneDto }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 20 20"
      width="20"
      height="20"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={cn('flex-none', TONE_FG[tone])}
    >
      <path d={TONE_ICON_PATH[tone]} />
    </svg>
  )
}
