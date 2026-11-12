import type { KeyboardEvent, ReactNode } from 'react'
import { cn } from '@/lib/class-names'

type SessionSurfaceProps = {
  label: string
  current?: boolean
  onSelect?: () => void
  className?: string
  children: ReactNode
}

/**
 * The selectable shape shared by session rows and cards: transparent at rest,
 * a light wash on hover, and a lifted card with a border while current.
 */
export function SessionSurface({ label, current, onSelect, className, children }: SessionSurfaceProps) {
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.target === event.currentTarget && (event.key === 'Enter' || event.key === ' ')) {
      event.preventDefault()
      onSelect?.()
    }
  }

  return (
    <div
      role="button"
      tabIndex={0}
      aria-label={label}
      aria-current={current ? 'true' : undefined}
      data-current={current ? 'true' : undefined}
      onClick={onSelect}
      onKeyDown={onKeyDown}
      className={cn(
        'flex min-w-0 flex-col rounded-lg border border-transparent text-sidebar-foreground',
        'can-hover:hover:bg-sidebar-row-hover',
        'data-[current=true]:border-sidebar-row-current-border data-[current=true]:bg-sidebar-row-current data-[current=true]:shadow-xs',
        'focus-visible:ring-2 focus-visible:ring-sidebar-ring focus-visible:outline-none focus-visible:ring-inset',
        className
      )}
    >
      {children}
    </div>
  )
}
