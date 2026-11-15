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
 * The selectable shape shared by session rows and cards (main.css, `sidebar-row`):
 * transparent at rest, a light wash on hover, and a lifted card with a border while current.
 * It is a `div` because it holds its own controls: the row's menu and the child toggle.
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
      className={cn('sidebar-row flex min-w-0 cursor-pointer flex-col', className)}
    >
      {children}
    </div>
  )
}
