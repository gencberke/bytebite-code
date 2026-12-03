// Design (pending proposal, GEN-289; not approved, not wired into the app).
import type { ReactNode } from 'react'

/**
 * The conversation of the floating layout, read directly on the art (GEN-289): the Turns as
 * today's composites, 64px apart so each question and its answer read as one unit (the accepted
 * proposal 2). Inside the floating frame its user bubble and its wells (code, a command, a list
 * of changes) turn to frosted glass, so the scene stays quiet behind text without a slab of
 * tone (main.css, slice B). Outside that frame it changes only the spacing.
 */
export function PlainFlow({ children }: { children: ReactNode }) {
  return (
    <div data-slot="plain-flow" className="flex flex-col gap-16">
      {children}
    </div>
  )
}
