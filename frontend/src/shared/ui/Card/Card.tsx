import type { ComponentProps, ElementType, HTMLAttributes, ReactNode } from 'react'

import { cn } from '@/shared/lib'

type CardHeadProps = {
  tone?: 'block' | 'deep'
  align?: 'center' | 'start'
  aside?: ReactNode
  as?: ElementType
  children: ReactNode
}

type CardBodyProps = HTMLAttributes<HTMLDivElement> & { flush?: boolean }

export function Card({ className, ...props }: ComponentProps<'div'>) {
  return <div className={cn('rounded-card border border-border bg-card', className)} {...props} />
}

function CardHead({
  tone = 'block',
  align = 'center',
  aside,
  as: Heading = 'h2',
  children,
}: CardHeadProps) {
  return (
    <div
      className={cn(
        'relative flex min-h-11 items-center px-4 py-3 text-on-header',
        'rounded-t-[calc(var(--radius-lg)-1px)] only:rounded-[calc(var(--radius-lg)-1px)]',
        tone === 'deep' ? 'bg-header-table' : 'bg-header-block',
      )}
    >
      <Heading
        className={cn(
          'flex-1 text-sm leading-5 font-semibold',
          align === 'center' ? 'text-center' : 'text-start',
        )}
      >
        {children}
      </Heading>
      {aside && (
        <span
          className={cn(
            'text-xs leading-4 opacity-80',
            align === 'center' ? 'absolute right-4' : 'ml-4',
          )}
        >
          {aside}
        </span>
      )}
    </div>
  )
}

function CardBody({ flush, className, ...props }: CardBodyProps) {
  return <div className={cn(!flush && 'p-4', className)} {...props} />
}

Card.Head = CardHead
Card.Body = CardBody
