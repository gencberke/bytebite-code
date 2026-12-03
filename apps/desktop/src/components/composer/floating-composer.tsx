// Design (pending proposal; GEN-289 drew it for the floating layout, and on 2026-12-03 the owner
// kept it alone, for today's shell, GEN-290): the card composer. The real composer stays
// `composer.tsx`; this only arranges it.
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
  /**
   * A quiet line under the card, in today's shell: an open Session's folder and branch at its
   * start (`ComposerLocation` with the branch picker) and how full its context is at its end
   * (`ContextUsageRing`). New session names its place in the headline and has none.
   */
  beneath?: { location?: ReactNode; context?: ReactNode }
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
export function FloatingComposer({ model, workMode, beneath, ...composer }: FloatingComposerProps) {
  return (
    <div data-slot="floating-composer" className="flex min-w-0 flex-col gap-1.5">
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
      {beneath?.location || beneath?.context ? (
        <div data-slot="composer-beneath" className="flex min-w-0 items-center justify-between gap-2 px-1.5">
          <div data-slot="composer-location" className="composer-track min-w-0 shrink">
            {beneath.location}
          </div>
          {beneath.context ? <div className="composer-track">{beneath.context}</div> : null}
        </div>
      ) : null}
    </div>
  )
}
