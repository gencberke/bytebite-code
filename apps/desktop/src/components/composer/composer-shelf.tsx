// Design (pending, 2026-11-25): the composer's location and run controls in a shelf attached under
// the pill, in place of the free row beneath it. Not wired to the engine.
import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'

type ComposerShelfProps = {
  /** Where the work happens: project and branch or worktree. */
  leading: ReactNode
  /** How it runs: permissions, model and effort, context. */
  trailing: ReactNode
  /** One shelf across the pill, or one under each end that hugs its controls. */
  variant?: 'whole' | 'split'
}

/**
 * The task tray's counterpart below the pill: the same glass surface, inset by the pill's corner so
 * its sides meet the pill's straight edge, tucked 8px under the pill so the two read as one piece.
 * The chips keep their track look (`composer-track`): plain icon and text that wash on hover.
 */
export function ComposerShelf({ leading, trailing, variant = 'whole' }: ComposerShelfProps) {
  if (variant === 'split') {
    return (
      <div data-slot="composer-shelf" className="mx-composer-tray flex min-w-0 items-start justify-between gap-2">
        <Shelf className="composer-track min-w-0 shrink! [&_button]:min-w-0 [&_button]:shrink!">{leading}</Shelf>
        <Shelf className="composer-track shrink-0">{trailing}</Shelf>
      </div>
    )
  }
  return (
    <Shelf data-slot="composer-shelf" className="mx-composer-tray justify-between gap-2">
      <div className="composer-track min-w-0 shrink! [&_button]:min-w-0 [&_button]:shrink!">{leading}</div>
      <div className="composer-track shrink-0">{trailing}</div>
    </Shelf>
  )
}

function Shelf({ children, className, ...props }: { children: ReactNode; className?: string; 'data-slot'?: string }) {
  return (
    <div
      {...props}
      className={cn(
        '-mt-2 flex min-w-0 items-center rounded-t-none rounded-b-xl border-t-0 px-1 pt-3 pb-1 surface-glass',
        className
      )}
    >
      {children}
    </div>
  )
}
