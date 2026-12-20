import { cn } from '@/shared/lib'

const COMPANY_URL = 'https://inti.expert/'

export function Logo({ small }: { small?: boolean }) {
  return (
    <a
      className={[
        'lcc-logo inline-flex flex-none transition-opacity duration-120 hover:opacity-80',
        'focus-visible:outline-2 focus-visible:outline-offset-4',
        'focus-visible:outline-field-border-active motion-reduce:transition-none',
      ].join(' ')}
      href={COMPANY_URL}
      target="_blank"
      rel="noopener noreferrer"
      aria-label="ИНТИ: открыть сайт в новой вкладке"
    >
      <svg
        aria-hidden="true"
        width="82"
        height="24"
        viewBox="0 0 82 24"
        className={cn('w-auto', small ? 'h-6' : 'h-8')}
      >
        <path
          fill="#0091da"
          d="M8.48 16.08c-.42-.36-.79-.78-1.08-1.25A11.99 11.99 0 0 0 12.7 24a12.05 12.05 0 0 0 9.7-6.11 13.1 13.1 0 0 1-13.92-1.8"
        />
        <path
          className="fill-[#0d253c] [[data-theme=dark]_&]:fill-white"
          d="M10.9 23.99a13.04 13.04 0 0 1-3.68-14.8 16.22 16.22 0 0 1 2.3-3.78c.25-.3 3.3-3.7 4.67-5.21A12.02 12.02 0 1 0 10.9 24"
        />
        <path
          fill="#99d6ea"
          d="M23.16 16.27A12 12 0 0 0 15.37.48L12.66 3.5c1.15 1.18 4.6 5.01 4.6 8.5a5.34 5.34 0 0 1-4.6 5.29 12 12 0 0 0 10.5-1.02Z"
        />
        <path
          className="fill-[#0d253c] [[data-theme=dark]_&]:fill-white"
          d="M30.63 21.8V3.31h3.93v18.5h-3.93ZM56.26 21.8h-4.98L43.23 7.81h-.12c.16 2.47.24 4.23.24 5.28v8.71h-3.51V3.31h4.96l8.03 13.85h.08c-.12-2.41-.2-4.1-.2-5.1V3.3h3.53v18.5h.02ZM68.7 21.8h-3.93V6.58h-5.02V3.3H73.7v3.27H68.7V21.8ZM77.2 21.8V3.31h3.93v18.5H77.2Z"
        />
      </svg>
    </a>
  )
}
