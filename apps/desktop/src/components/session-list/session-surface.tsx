import type { KeyboardEvent, ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { SessionPreview } from './session-preview'
import type { SessionPreviewView } from './session-preview-view'

type SessionSurfaceProps = {
  label: string
  preview?: SessionPreviewView
  /** The action menu can hide the state icon while the row has keyboard focus. */
  description?: string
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
export function SessionSurface({
  label,
  preview,
  description,
  current,
  onSelect,
  className,
  children
}: SessionSurfaceProps) {
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.target === event.currentTarget && (event.key === 'Enter' || event.key === ' ')) {
      event.preventDefault()
      onSelect?.()
    }
  }

  const surface = (
    <div
      role="button"
      tabIndex={0}
      aria-label={label}
      aria-description={description}
      aria-current={current ? 'true' : undefined}
      data-current={current ? 'true' : undefined}
      onClick={onSelect}
      onKeyDown={onKeyDown}
      className={cn('sidebar-row flex min-w-0 cursor-pointer flex-col', className)}
    >
      {children}
    </div>
  )
  return preview ? <SessionPreview view={preview}>{surface}</SessionPreview> : surface
}
