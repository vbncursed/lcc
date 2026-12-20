import type { ComponentProps } from 'react'

import { cn } from '@/shared/lib'

type ButtonProps = ComponentProps<'button'> & {
  variant?: 'outline' | 'link'
  size?: 'md' | 'touch'
}

const OUTLINE = [
  'inline-flex cursor-pointer items-center justify-center rounded-control border',
  'border-field-border-active bg-button-bg px-4 text-sm font-semibold text-button-text',
  'transition-[color,background-color,border-color,transform] duration-150 ease-out',
  'hover:bg-selected enabled:active:scale-[0.98] enabled:active:bg-selected',
  'motion-reduce:active:scale-100 disabled:cursor-not-allowed disabled:opacity-50',
  'disabled:hover:bg-button-bg',
].join(' ')
const LINK = 'min-h-11 cursor-pointer text-sm text-link underline'
const FOCUS =
  'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-field-border-active'

export function Button({
  variant = 'outline',
  size = 'md',
  type = 'button',
  className,
  ...props
}: ButtonProps) {
  const outline = variant === 'outline'
  return (
    <button
      {...props}
      type={type}
      data-variant={variant}
      className={cn(
        outline ? OUTLINE : LINK,
        FOCUS,
        outline && (size === 'touch' ? 'h-11' : 'h-9 max-md:h-11'),
        className,
      )}
    />
  )
}
