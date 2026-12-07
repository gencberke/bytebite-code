// The card composer (owner, 2026-12-03, GEN-290): the shape kept from the GEN-289 drawings for
// today's shell. The real composer stays `composer.tsx`; this only arranges it.
import type { ComponentProps, ReactNode } from 'react'
import { Composer } from './composer'

type CardComposerProps = Omit<ComponentProps<typeof Composer>, 'locationControls' | 'className'> & {
  /** How the agent works, as its glyph alone and first among the controls (`RuntimeModePicker` with `iconOnly`). */
  workMode?: ReactNode
  /** What runs the Session, after the work mode (`ModelOptionsPicker`). */
  model: ReactNode
  /** Pending (GEN-74, variant C): where New session works, after the model. */
  place?: ReactNode
  /** Pending (GEN-73): a choice about what Send does, such as compacting first, last on the track. */
  beforeSend?: ReactNode
}

/**
 * One glass card: the draft across its top, and a foot row inside it with Attach, the work mode as
 * its glyph and the model with its effort from its start, and the round Send or Stop at its end.
 * Nothing sits under it: New session names its place in the headline, and an open Session's
 * folder, branch and context are in its details. It is `Composer` with its controls on one track
 * in the foot, so its keys, the `/` menu, attachments, skills and reasons behave as before, and
 * the track drops its labels to their icons when they no longer fit. An empty draft keeps two
 * lines' room (main.css).
 */
export function CardComposer({ model, workMode, place, beforeSend, ...composer }: CardComposerProps) {
  return (
    <div data-slot="card-composer" className="flex min-w-0 flex-col">
      <Composer
        {...composer}
        // The controls' one track follows Attach; the read-only actions, when shown, follow it.
        locationControls={
          <>
            {workMode}
            {model}
            {place}
            {beforeSend}
          </>
        }
      />
    </div>
  )
}
