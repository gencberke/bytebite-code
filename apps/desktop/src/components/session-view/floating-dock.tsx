// Design (pending proposal, GEN-289; not approved, not wired into the app).
import type { ReactNode } from 'react'

/**
 * The work dock of the floating layout: what waits above the composer (a Request card, the
 * running Turn's task list) takes the composer's frosted glass, so the dock and the composer
 * read as one stack on the art (GEN-289). It adds no box of its own: its items stay the
 * session view's dock items, with today's gaps and trays, and the frame restyles them
 * (main.css, slice B).
 */
export function FloatingDock({ children }: { children: ReactNode }) {
  return (
    <div data-slot="floating-dock" className="contents">
      {children}
    </div>
  )
}
