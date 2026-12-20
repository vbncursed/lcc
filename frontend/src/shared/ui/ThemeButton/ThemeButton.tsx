import type { Theme } from '@/shared/lib'

const MOON = 'M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z'

const RAYS = [
  'M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4',
  'M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
].join('')

export function ThemeButton({ theme, onToggle }: { theme: Theme; onToggle: () => void }) {
  const isLight = theme === 'light'
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-label={isLight ? 'Включить тёмную тему' : 'Включить светлую тему'}
      className={[
        'inline-flex size-11 cursor-pointer items-center justify-center rounded-full border',
        'border-field-border-active bg-button-bg text-button-text',
        'transition-[color,background-color,transform] duration-150 hover:bg-selected',
        'focus-visible:outline-2 focus-visible:outline-offset-2',
        'focus-visible:outline-field-border-active active:scale-[0.97] active:bg-selected',
        'motion-reduce:active:scale-100',
      ].join(' ')}
    >
      <svg
        aria-hidden="true"
        viewBox="0 0 24 24"
        className="size-5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {isLight ? (
          <path d={MOON} />
        ) : (
          <>
            <circle cx="12" cy="12" r="4" />
            <path d={RAYS} />
          </>
        )}
      </svg>
    </button>
  )
}
