// Design (pending proposal, GEN-289; not approved, not wired into the app): the composer of the
// floating layout. The real composer stays `composer.tsx`; this only arranges it.
import type { ComponentProps, ReactNode } from 'react'
import { Composer } from './composer'

type FloatingComposerProps = Omit<
  ComponentProps<typeof Composer>,
  'locationControls' | 'leadingControls' | 'trailingControls' | 'controlsPlacement' | 'className'
> & {
  /** How the agent works, as its glyph alone and first among the controls (`RuntimeModePicker` with `iconOnly`). */
  workMode?: ReactNode
  /** What runs the Session, after the work mode (`ModelOptionsPicker`). */
  model: ReactNode
}

/**
 * One glass card (owner's choice among the drawn variations, 2026-12-03): the draft across its
 * top, and a foot row inside it with Attach, the work mode as its glyph and the model with its
 * effort from its start, and the round Send or Stop at its end. The Session's folder and branch
 * are not repeated here, nor how full the context is: the Session's Workspace and Agent cards
 * carry them. It is today's `Composer` with its controls on one track in the foot, so its keys,
 * the `/` menu, attachments, skills and reasons behave as they do now, and the track drops its
 * labels to their icons when they no longer fit. The floating frame gives it a frosted fill and
 * two lines' room for an empty draft (main.css, slice B).
 */
export function FloatingComposer({ model, workMode, ...composer }: FloatingComposerProps) {
  return (
    <div data-slot="floating-composer" className="flex min-w-0 flex-col">
      <Composer
        {...composer}
        controlsPlacement="foot"
        // The controls' one track follows Attach; the read-only actions, when shown, follow it.
        locationControls={
          <>
            {workMode}
            {model}
          </>
        }
      />
    </div>
  )
}
