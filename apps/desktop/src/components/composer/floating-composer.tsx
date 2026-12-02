// Design (pending proposal, GEN-289; not approved, not wired into the app): the composer of the
// floating layout. The real composer stays `composer.tsx`; this only arranges it.
import type { ComponentProps, ReactNode } from 'react'
import { Composer } from './composer'

/**
 * How the floating composer holds its controls (GEN-289 composer variations; `line` is the one
 * drawn first, the others are proposals for the owner to compare):
 * - `line`: one bar; the controls on a faint line under it, on the art.
 * - `card`: one glass card; the draft across the top, a foot row inside it with Attach and the
 *   controls from its start and Send at its end.
 * - `footed`: the bar with a recessed strip set into its foot, inside one outline, holding the controls.
 * - `inline`: one slim pill; the controls sit inside it before Send, nothing under it.
 * - `capsule`: the bar, and the controls gathered in their own small glass capsule under its start.
 */
export type FloatingComposerVariant = 'line' | 'card' | 'footed' | 'inline' | 'capsule'

const placement = {
  line: 'below',
  card: 'foot',
  footed: 'below',
  inline: 'bar',
  capsule: 'below'
} as const satisfies Record<FloatingComposerVariant, ComponentProps<typeof Composer>['controlsPlacement']>

type FloatingComposerProps = Omit<
  ComponentProps<typeof Composer>,
  'locationControls' | 'leadingControls' | 'trailingControls' | 'controlsPlacement' | 'className'
> & {
  /** What runs the Session, first among the controls (`ModelOptionsPicker`). */
  model: ReactNode
  /** How the agent works, as its glyph alone (`RuntimeModePicker` with `iconOnly`). */
  workMode?: ReactNode
  /** How full the context is (`ContextUsageRing` with its percentage). */
  context?: ReactNode
  variant?: FloatingComposerVariant
}

/**
 * One bar after the owner's reference (GEN-289): Attach, the draft and the round Send or Stop,
 * and the controls in their order: the model with its effort, the work mode as its glyph, the
 * context ring. The Session's folder and branch are not repeated here: the Session's Workspace
 * card carries them (owner, 2026-12-02). Where the controls sit is the `variant`. It is today's
 * `Composer` with its controls on one track, so its keys, the `/` menu, attachments, skills and
 * reasons behave as they do now, and the track drops its labels to their icons when they no
 * longer fit. The floating frame gives it a frosted fill (main.css, slice B and its variations).
 */
export function FloatingComposer({ model, workMode, context, variant = 'line', ...composer }: FloatingComposerProps) {
  return (
    <div data-slot="floating-composer" data-variant={variant} className="flex min-w-0 flex-col">
      <Composer
        {...composer}
        controlsPlacement={placement[variant]}
        // The controls' one track starts at their row's start; the read-only actions, when shown, follow it.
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
