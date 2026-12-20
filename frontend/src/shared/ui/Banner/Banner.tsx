import type { ReactNode } from 'react'

import { Button } from '../Button'

type BannerProps = {
  children: ReactNode
  role?: 'alert' | 'status'
  onRetry?: () => void
}

export function Banner({ children, role = 'alert', onRetry }: BannerProps) {
  return (
    <div
      role={role}
      className={[
        'flex gap-3 rounded-control border border-error bg-error-bg px-4 py-3 text-sm leading-5',
        'text-text',
      ].join(' ')}
    >
      <svg
        aria-hidden="true"
        viewBox="0 0 16 16"
        width="16"
        height="16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        className="mt-0.5 flex-none text-error"
      >
        <circle cx="8" cy="8" r="6.5" />
        <path d="M8 4.5v4M8 11v.01" />
      </svg>
      <div className="flex min-w-0 flex-col items-start gap-2 wrap-anywhere">
        {children}
        {onRetry && <Button onClick={onRetry}>Повторить</Button>}
      </div>
    </div>
  )
}
