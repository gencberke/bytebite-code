// Design (pending proposal, GEN-289; not approved, not wired into the app): the composer of the
// floating layout. The real composer stays `composer.tsx`; this only arranges it.
import type { ComponentProps, ReactNode } from 'react'
import { Composer } from './composer'

type FloatingComposerProps = Omit<
  ComponentProps<typeof Composer>,
  'locationControls' | 'leadingControls' | 'trailingControls' | 'className'
> & {
  /** What runs the Session, first on the line under the bar (`ModelOptionsPicker`). */
  model: ReactNode
  /** How the agent works, as its glyph alone (`RuntimeModePicker` with `iconOnly`). */
  workMode?: ReactNode
  /** How full the context is (`ContextUsageRing` with its percentage). */
  context?: ReactNode
}

/**
 * One bar after the owner's reference (GEN-289): Attach, the draft and the round Send or Stop,
 * nothing else. Under it one faint line, from its start: the model with its effort, the work
 * mode as its glyph, the context ring; its end stays empty. The Session's folder and branch are
 * not repeated here: the Session's Workspace card carries them (owner, 2026-12-02). It is today's
 * `Composer` with its controls on one track, so its keys, the `/` menu, attachments, skills and
 * reasons behave as they do now, and the track drops its labels to their icons when they no
 * longer fit. The floating frame gives the bar a frosted fill (main.css, slice B).
 */
export function FloatingComposer({ model, workMode, context, ...composer }: FloatingComposerProps) {
  return (
    <div data-slot="floating-composer" className="flex min-w-0 flex-col">
      <Composer
        {...composer}
        // The line's one track starts under Attach; the read-only actions, when shown, follow it.
        locationControls={
          <>
            {model}
            {workMode}
            {context}
          </>
        }
      />
    </div>
  )
}
